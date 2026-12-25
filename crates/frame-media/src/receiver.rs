//! Receiver pipeline: SRT input -> MPEG-TS demux -> H.264/AAC decode ->
//! display/audio sinks.
//!
//! The SRT transport runs in a dedicated tokio runtime thread. It sends
//! received payloads through a bounded channel to a feeder thread that pushes
//! buffers into a GStreamer `appsrc`. Bounded queues protect memory; when the
//! pipeline stalls, `appsrc` backpressure propagates to the transport.

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use frame_core::{FrameConfig, TransportRole};
use frame_transport::{
    ReconnectPolicy, SrtSettings, TransportConnection, TransportError, TransportListener,
    TransportSettings, TransportStats,
};
use gst::prelude::*;
use gst_app::AppSrc;
use gstreamer as gst;
use gstreamer_app as gst_app;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{mpsc, watch};

const FEED_CHANNEL_CAPACITY: usize = 64;
const APPSRC_MAX_BYTES: u64 = 2_000_000;
const APPSRC_MAX_TIME_NS: u64 = 2_000_000_000;
const QUEUE_MAX_BUFFERS: u32 = 64;
const QUEUE_MAX_BYTES: u32 = 2_000_000;
const QUEUE_MAX_TIME_NS: u64 = 1_000_000_000;

/// Local capability probe results for the runtime report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CapabilityProbe {
    /// GStreamer initialized and the required receiver elements are present.
    pub media_engine: bool,
    /// A local SRT listener could be bound.
    pub srt_transport: bool,
}

/// Probe GStreamer receiver elements and a loopback SRT listener bind.
#[must_use]
pub fn probe_capabilities(audio_enabled: bool, output: ReceiverOutput) -> CapabilityProbe {
    let media_engine =
        gst::init().is_ok() && validate_required_elements(audio_enabled, output).is_ok();
    let srt_transport = probe_srt_listener();
    CapabilityProbe {
        media_engine,
        srt_transport,
    }
}

fn probe_srt_listener() -> bool {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };
    runtime.block_on(async {
        let settings = TransportSettings::Srt(SrtSettings {
            role: TransportRole::Listener,
            address: Ipv4Addr::LOCALHOST,
            port: 0,
            latency: Duration::from_millis(120),
            connect_timeout: Duration::from_millis(1000),
            peer_idle_timeout: Duration::from_millis(1000),
            reconnect: ReconnectPolicy::default(),
        });
        TransportListener::bind(&settings).await.is_ok()
    })
}

/// Errors from the media engine.
#[derive(Debug, Error)]
pub enum MediaError {
    /// GStreamer could not be initialized.
    #[error("GStreamer initialization failed: {0}")]
    Init(String),
    /// A required GStreamer element is not installed.
    #[error("required GStreamer element '{0}' is not available")]
    MissingElement(String),
    /// The receiver pipeline could not be built or changed state.
    #[error("receiver pipeline failed: {0}")]
    Pipeline(String),
    /// Pipeline state change failed.
    #[error("receiver pipeline state change failed: {0}")]
    State(String),
    /// Transport configuration or connection error.
    #[error("receiver transport error: {0}")]
    Transport(#[from] TransportError),
    /// Start was requested while the receiver was already running.
    #[error("receiver is already running")]
    AlreadyRunning,
    /// Stop was requested while the receiver was not running.
    #[error("receiver is not running")]
    NotRunning,
    /// A worker thread could not be created or blocked.
    #[error("receiver worker thread failed: {0}")]
    Thread(String),
}

/// Where decoded media goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReceiverOutput {
    /// Display video and play audio with GStreamer auto-selected platform
    /// sinks (`autovideosink` and `autoaudiosink`).
    #[default]
    DisplayAndAudio,
    /// Decode to null sinks (`fakesink`) for headless validation and tests.
    Null,
}

/// Monitoring snapshot for a receiver pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ReceiverStats {
    /// Decoded video frames that reached the video decoder output.
    pub video_frames: u64,
    /// Decoded audio buffers that reached the audio decoder output.
    pub audio_buffers: u64,
    /// Decoded video width in pixels, when known.
    pub video_width: Option<u32>,
    /// Decoded video height in pixels, when known.
    pub video_height: Option<u32>,
    /// Decoded audio sample rate in hertz, when known.
    pub audio_sample_rate: Option<u32>,
    /// Decoded audio channel count, when known.
    pub audio_channels: Option<u32>,
    /// Latest SRT transport statistics snapshot.
    pub transport: TransportStats,
    /// Whether the pipeline reached end of stream.
    pub eos: bool,
    /// First pipeline or transport error, if any.
    pub error: Option<String>,
}

struct SharedState {
    video_frames: AtomicU64,
    audio_buffers: AtomicU64,
    video_width: AtomicU32,
    video_height: AtomicU32,
    audio_sample_rate: AtomicU32,
    audio_channels: AtomicU32,
    eos: AtomicBool,
    transport_stats: Mutex<TransportStats>,
    last_error: Mutex<Option<String>>,
}

impl SharedState {
    fn new() -> Self {
        Self {
            video_frames: AtomicU64::new(0),
            audio_buffers: AtomicU64::new(0),
            video_width: AtomicU32::new(0),
            video_height: AtomicU32::new(0),
            audio_sample_rate: AtomicU32::new(0),
            audio_channels: AtomicU32::new(0),
            eos: AtomicBool::new(false),
            transport_stats: Mutex::new(TransportStats::default()),
            last_error: Mutex::new(None),
        }
    }

    fn set_error(&self, message: String) {
        let stored = {
            let mut slot = self
                .last_error
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if slot.is_none() {
                *slot = Some(message.clone());
                true
            } else {
                false
            }
        };
        if stored {
            tracing::error!(error = %message, "receiver error");
        }
    }

    fn update_transport_stats(&self, stats: TransportStats) {
        *self
            .transport_stats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = stats;
    }

    fn record_video_buffer(&self, pad: &gst::Pad) {
        self.video_frames.fetch_add(1, Ordering::Relaxed);
        if self.video_width.load(Ordering::Relaxed) == 0 {
            if let Some(caps) = pad.current_caps() {
                if let Some(structure) = caps.structure(0) {
                    let width = structure
                        .get::<i32>("width")
                        .ok()
                        .and_then(|value| u32::try_from(value).ok());
                    let height = structure
                        .get::<i32>("height")
                        .ok()
                        .and_then(|value| u32::try_from(value).ok());
                    if let (Some(width), Some(height)) = (width, height) {
                        self.video_width.store(width, Ordering::Relaxed);
                        self.video_height.store(height, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    fn record_audio_buffer(&self, pad: &gst::Pad) {
        self.audio_buffers.fetch_add(1, Ordering::Relaxed);
        if self.audio_sample_rate.load(Ordering::Relaxed) == 0 {
            if let Some(caps) = pad.current_caps() {
                if let Some(structure) = caps.structure(0) {
                    let rate = structure
                        .get::<i32>("rate")
                        .ok()
                        .and_then(|value| u32::try_from(value).ok());
                    let channels = structure
                        .get::<i32>("channels")
                        .ok()
                        .and_then(|value| u32::try_from(value).ok());
                    if let (Some(rate), Some(channels)) = (rate, channels) {
                        self.audio_sample_rate.store(rate, Ordering::Relaxed);
                        self.audio_channels.store(channels, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    fn snapshot(&self) -> ReceiverStats {
        let transport = self
            .transport_stats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let optional = |value: u32| if value == 0 { None } else { Some(value) };
        ReceiverStats {
            video_frames: self.video_frames.load(Ordering::Relaxed),
            audio_buffers: self.audio_buffers.load(Ordering::Relaxed),
            video_width: optional(self.video_width.load(Ordering::Relaxed)),
            video_height: optional(self.video_height.load(Ordering::Relaxed)),
            audio_sample_rate: optional(self.audio_sample_rate.load(Ordering::Relaxed)),
            audio_channels: optional(self.audio_channels.load(Ordering::Relaxed)),
            transport,
            eos: self.eos.load(Ordering::Relaxed),
            error: self
                .last_error
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        }
    }
}

/// Receiver pipeline that receives SRT MPEG-TS media and decodes it with
/// GStreamer.
pub struct ReceiverPipeline {
    pipeline: gst::Pipeline,
    appsrc: AppSrc,
    bus: gst::Bus,
    shared: Arc<SharedState>,
    transport_settings: TransportSettings,
    audio_enabled: bool,
    stop_tx: Option<watch::Sender<bool>>,
    transport_thread: Option<std::thread::JoinHandle<()>>,
    feeder_thread: Option<std::thread::JoinHandle<()>>,
    running: bool,
}

impl ReceiverPipeline {
    /// Build the receiver pipeline from validated configuration.
    ///
    /// This checks the transport settings and the required GStreamer
    /// elements. The pipeline does not run until [`start`](Self::start).
    pub fn new(config: &FrameConfig, output: ReceiverOutput) -> Result<Self, MediaError> {
        let transport_settings = TransportSettings::from_transport_config(&config.transport)?;
        gst::init().map_err(|error| MediaError::Init(error.to_string()))?;
        validate_required_elements(config.audio.enabled, output)?;

        let pipeline = gst::Pipeline::new();
        let caps = gst::Caps::builder("video/mpegts")
            .field("systemstream", true)
            .build();
        let appsrc_element = gst::ElementFactory::make("appsrc")
            .name("frame-src")
            .property("is-live", true)
            .property("format", gst::Format::Time)
            .property("do-timestamp", true)
            .property("max-bytes", APPSRC_MAX_BYTES)
            .property("max-time", APPSRC_MAX_TIME_NS)
            .property("block", true)
            .property("caps", &caps)
            .build()
            .map_err(|error| MediaError::Pipeline(format!("create appsrc: {error}")))?;
        let appsrc = appsrc_element
            .clone()
            .downcast::<AppSrc>()
            .map_err(|_| MediaError::Pipeline("appsrc has an unexpected type".to_owned()))?;
        let demux = gst::ElementFactory::make("tsdemux")
            .name("demux")
            .build()
            .map_err(|error| MediaError::Pipeline(format!("create tsdemux: {error}")))?;
        pipeline
            .add(&appsrc_element)
            .map_err(|error| MediaError::Pipeline(format!("add appsrc: {error}")))?;
        pipeline
            .add(&demux)
            .map_err(|error| MediaError::Pipeline(format!("add tsdemux: {error}")))?;
        appsrc_element
            .link(&demux)
            .map_err(|error| MediaError::Pipeline(format!("link appsrc -> tsdemux: {error}")))?;

        let shared = Arc::new(SharedState::new());
        let pipeline_weak = pipeline.downgrade();
        let pad_shared = shared.clone();
        let audio_enabled = config.audio.enabled;
        demux.connect_pad_added(move |_demux, pad| {
            if let Err(error) =
                handle_pad_added(pad, &pipeline_weak, &pad_shared, output, audio_enabled)
            {
                pad_shared.set_error(format!("receiver pipeline: {error}"));
            }
        });

        let bus = pipeline
            .bus()
            .ok_or_else(|| MediaError::Pipeline("pipeline bus is missing".to_owned()))?;
        tracing::info!(
            role = ?transport_settings.role(),
            audio = audio_enabled,
            "receiver pipeline built"
        );
        Ok(Self {
            pipeline,
            appsrc,
            bus,
            shared,
            transport_settings,
            audio_enabled,
            stop_tx: None,
            transport_thread: None,
            feeder_thread: None,
            running: false,
        })
    }

    /// Start the pipeline and the SRT transport worker.
    pub fn start(&mut self) -> Result<(), MediaError> {
        if self.running {
            return Err(MediaError::AlreadyRunning);
        }
        self.pipeline
            .set_state(gst::State::Playing)
            .map_err(|error| MediaError::State(error.to_string()))?;

        let (stop_tx, stop_rx) = watch::channel(false);
        let (feed_tx, feed_rx) = mpsc::channel::<Vec<u8>>(FEED_CHANNEL_CAPACITY);
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                let _ = self.pipeline.set_state(gst::State::Null);
                return Err(MediaError::Thread(error.to_string()));
            }
        };

        let appsrc = self.appsrc.clone();
        let feeder_shared = self.shared.clone();
        let feeder_thread = match std::thread::Builder::new()
            .name("frame-recv-feed".to_owned())
            .spawn(move || run_feeder(appsrc, feed_rx, feeder_shared))
        {
            Ok(handle) => handle,
            Err(error) => {
                let _ = self.pipeline.set_state(gst::State::Null);
                return Err(MediaError::Thread(error.to_string()));
            }
        };

        let settings = self.transport_settings.clone();
        let transport_shared = self.shared.clone();
        let loop_shared = self.shared.clone();
        let transport_thread = match std::thread::Builder::new()
            .name("frame-srt-recv".to_owned())
            .spawn(move || {
                let result =
                    runtime.block_on(run_transport(settings, feed_tx, loop_shared, stop_rx));
                if let Err(error) = result {
                    transport_shared.set_error(format!("transport: {error}"));
                }
            }) {
            Ok(handle) => handle,
            Err(error) => {
                drop(stop_tx);
                let _ = feeder_thread.join();
                let _ = self.pipeline.set_state(gst::State::Null);
                return Err(MediaError::Thread(error.to_string()));
            }
        };

        self.stop_tx = Some(stop_tx);
        self.transport_thread = Some(transport_thread);
        self.feeder_thread = Some(feeder_thread);
        self.running = true;
        tracing::info!(
            role = ?self.transport_settings.role(),
            audio = self.audio_enabled,
            "receiver started"
        );
        Ok(())
    }

    /// Drain GStreamer bus messages and return a monitoring snapshot.
    pub fn stats(&mut self) -> ReceiverStats {
        self.drain_bus();
        self.snapshot()
    }

    /// Stop input, drain the pipeline briefly, set it to `Null`, and join
    /// worker threads. Returns the final monitoring snapshot.
    pub fn stop(&mut self) -> Result<ReceiverStats, MediaError> {
        if !self.running {
            return Err(MediaError::NotRunning);
        }
        self.running = false;
        if let Some(stop_tx) = self.stop_tx.take() {
            let _ = stop_tx.send(true);
        }

        let deadline = Instant::now() + Duration::from_millis(800);
        while Instant::now() < deadline {
            if self
                .transport_thread
                .as_ref()
                .is_none_or(|handle| handle.is_finished())
                && self
                    .feeder_thread
                    .as_ref()
                    .is_none_or(|handle| handle.is_finished())
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let drained = self
            .transport_thread
            .as_ref()
            .is_none_or(|handle| handle.is_finished())
            && self
                .feeder_thread
                .as_ref()
                .is_none_or(|handle| handle.is_finished());
        if drained {
            let drain_deadline = Instant::now() + Duration::from_millis(800);
            while Instant::now() < drain_deadline
                && !self.shared.eos.load(Ordering::Relaxed)
                && self
                    .shared
                    .last_error
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .is_none()
            {
                if let Some(message) = self.bus.timed_pop_filtered(
                    Some(gst::ClockTime::from_mseconds(50)),
                    &[gst::MessageType::Eos, gst::MessageType::Error],
                ) {
                    self.handle_bus_message(&message);
                }
            }
        }

        let _ = self.pipeline.set_state(gst::State::Null);
        if let Some(handle) = self.transport_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.feeder_thread.take() {
            let _ = handle.join();
        }
        self.drain_bus();
        let stats = self.snapshot();
        tracing::info!(
            video_frames = stats.video_frames,
            audio_buffers = stats.audio_buffers,
            "receiver stopped"
        );
        Ok(stats)
    }

    fn drain_bus(&self) {
        while let Some(message) = self.bus.pop_filtered(&[
            gst::MessageType::Error,
            gst::MessageType::Eos,
            gst::MessageType::Warning,
        ]) {
            self.handle_bus_message(&message);
        }
    }

    fn handle_bus_message(&self, message: &gst::Message) {
        match message.view() {
            gst::MessageView::Error(error) => {
                let source = error
                    .src()
                    .map(|source| source.path_string().to_string())
                    .unwrap_or_else(|| "pipeline".to_owned());
                let debug = error
                    .debug()
                    .map(|debug| debug.to_string())
                    .unwrap_or_default();
                let text = if debug.is_empty() {
                    format!("GStreamer error from {source}: {}", error.error())
                } else {
                    format!("GStreamer error from {source}: {} ({debug})", error.error())
                };
                self.shared.set_error(text);
            }
            gst::MessageView::Eos(_) => {
                self.shared.eos.store(true, Ordering::Relaxed);
            }
            gst::MessageView::Warning(warning) => {
                let source = warning
                    .src()
                    .map(|source| source.path_string().to_string())
                    .unwrap_or_else(|| "pipeline".to_owned());
                tracing::warn!(source = %source, "GStreamer warning: {}", warning.error());
            }
            _ => {}
        }
    }

    fn snapshot(&self) -> ReceiverStats {
        self.shared.snapshot()
    }
}

impl Drop for ReceiverPipeline {
    fn drop(&mut self) {
        if self.running {
            let _ = self.stop();
        } else if self.pipeline.current_state() != gst::State::Null {
            let _ = self.pipeline.set_state(gst::State::Null);
        }
    }
}

fn validate_required_elements(
    audio_enabled: bool,
    output: ReceiverOutput,
) -> Result<(), MediaError> {
    for name in [
        "appsrc",
        "tsdemux",
        "queue",
        "h264parse",
        "videoconvert",
        video_sink_name(output),
    ] {
        require_factory(name)?;
    }
    require_any_factory(&["avdec_h264", "vtdec", "openh264dec"])?;
    if audio_enabled {
        for name in [
            "aacparse",
            "audioconvert",
            "audioresample",
            audio_sink_name(output),
        ] {
            require_factory(name)?;
        }
        require_any_factory(&["avdec_aac", "faad"])?;
    }
    Ok(())
}

fn require_factory(name: &str) -> Result<(), MediaError> {
    if gst::ElementFactory::find(name).is_none() {
        return Err(MediaError::MissingElement(name.to_owned()));
    }
    Ok(())
}

fn require_any_factory(candidates: &[&str]) -> Result<(), MediaError> {
    if candidates
        .iter()
        .any(|name| gst::ElementFactory::find(name).is_some())
    {
        Ok(())
    } else {
        Err(MediaError::MissingElement(candidates.join(" or ")))
    }
}

fn video_sink_name(output: ReceiverOutput) -> &'static str {
    match output {
        ReceiverOutput::DisplayAndAudio => "autovideosink",
        ReceiverOutput::Null => "fakesink",
    }
}

fn audio_sink_name(output: ReceiverOutput) -> &'static str {
    match output {
        ReceiverOutput::DisplayAndAudio => "autoaudiosink",
        ReceiverOutput::Null => "fakesink",
    }
}

fn make_simple(factory: &str, name: &str) -> Result<gst::Element, MediaError> {
    gst::ElementFactory::make(factory)
        .name(name)
        .build()
        .map_err(|error| MediaError::Pipeline(format!("create {factory}: {error}")))
}

fn make_decoder(candidates: &[&str], name: &str) -> Result<gst::Element, MediaError> {
    for factory in candidates {
        if gst::ElementFactory::find(factory).is_some() {
            return make_simple(factory, name);
        }
    }
    Err(MediaError::MissingElement(candidates.join(" or ")))
}

fn make_sink(
    factory: &str,
    name: &str,
    output: ReceiverOutput,
) -> Result<gst::Element, MediaError> {
    if output == ReceiverOutput::Null {
        gst::ElementFactory::make(factory)
            .name(name)
            .property("sync", false)
            .property("async", false)
            .build()
            .map_err(|error| MediaError::Pipeline(format!("create {factory}: {error}")))
    } else {
        make_simple(factory, name)
    }
}

fn add_branch(pipeline: &gst::Pipeline, elements: &[&gst::Element]) -> Result<(), MediaError> {
    for element in elements {
        pipeline
            .add(*element)
            .map_err(|error| MediaError::Pipeline(format!("add {}: {error}", element.name())))?;
    }
    for pair in elements.windows(2) {
        pair[0].link(pair[1]).map_err(|error| {
            MediaError::Pipeline(format!(
                "link {} -> {}: {error}",
                pair[0].name(),
                pair[1].name()
            ))
        })?;
    }
    Ok(())
}

fn activate_branch(elements: &[&gst::Element]) -> Result<(), MediaError> {
    for element in elements {
        element.sync_state_with_parent().map_err(|error| {
            MediaError::Pipeline(format!("activate {}: {error}", element.name()))
        })?;
    }
    Ok(())
}

fn handle_pad_added(
    pad: &gst::Pad,
    pipeline_weak: &gst::glib::WeakRef<gst::Pipeline>,
    shared: &Arc<SharedState>,
    output: ReceiverOutput,
    audio_enabled: bool,
) -> Result<(), MediaError> {
    let Some(pipeline) = pipeline_weak.upgrade() else {
        return Ok(());
    };
    let caps = match pad.current_caps() {
        Some(caps) => caps,
        None => pad.query_caps(None),
    };
    let Some(structure) = caps.structure(0) else {
        return attach_drain(&pipeline, pad)
            .map_err(|error| MediaError::Pipeline(format!("drain pad {}: {error}", pad.name())));
    };
    let media_type = structure.name();
    if media_type == "video/x-h264" {
        build_video_branch(&pipeline, pad, shared, output).map_err(|error| {
            MediaError::Pipeline(format!("video branch on {}: {error}", pad.name()))
        })
    } else if media_type == "audio/mpeg" && audio_enabled {
        let is_aac = structure.get::<i32>("mpegversion").ok() == Some(4);
        if is_aac {
            build_audio_branch(&pipeline, pad, shared, output).map_err(|error| {
                MediaError::Pipeline(format!("audio branch on {}: {error}", pad.name()))
            })
        } else {
            attach_drain(&pipeline, pad)
                .map_err(|error| MediaError::Pipeline(format!("drain pad {}: {error}", pad.name())))
        }
    } else {
        tracing::debug!(pad = %pad.name(), caps = %caps, "draining unused receiver stream");
        attach_drain(&pipeline, pad)
            .map_err(|error| MediaError::Pipeline(format!("drain pad {}: {error}", pad.name())))
    }
}

fn attach_drain(pipeline: &gst::Pipeline, pad: &gst::Pad) -> Result<(), String> {
    let sink = gst::ElementFactory::make("fakesink")
        .name(format!("drain-{}", pad.name()))
        .property("sync", false)
        .property("async", false)
        .build()
        .map_err(|error| format!("create fakesink: {error}"))?;
    pipeline
        .add(&sink)
        .map_err(|error| format!("add fakesink: {error}"))?;
    let sink_pad = sink
        .static_pad("sink")
        .ok_or_else(|| "fakesink has no sink pad".to_owned())?;
    pad.link(&sink_pad)
        .map_err(|error| format!("link pad to fakesink: {error}"))?;
    sink.sync_state_with_parent()
        .map_err(|error| format!("activate fakesink: {error}"))?;
    Ok(())
}

fn build_video_branch(
    pipeline: &gst::Pipeline,
    pad: &gst::Pad,
    shared: &Arc<SharedState>,
    output: ReceiverOutput,
) -> Result<(), MediaError> {
    let tag = pad.name();
    let queue = gst::ElementFactory::make("queue")
        .name(format!("video-queue-{tag}"))
        .property("max-size-buffers", QUEUE_MAX_BUFFERS)
        .property("max-size-bytes", QUEUE_MAX_BYTES)
        .property("max-size-time", QUEUE_MAX_TIME_NS)
        .build()
        .map_err(|error| MediaError::Pipeline(format!("create video queue: {error}")))?;
    let parse = make_simple("h264parse", &format!("video-parse-{tag}"))?;
    let decoder = make_decoder(
        &["avdec_h264", "vtdec", "openh264dec"],
        &format!("video-decode-{tag}"),
    )?;
    let convert = make_simple("videoconvert", &format!("video-convert-{tag}"))?;
    let sink = make_sink(
        video_sink_name(output),
        &format!("video-sink-{tag}"),
        output,
    )?;
    let elements = [&queue, &parse, &decoder, &convert, &sink];
    add_branch(pipeline, &elements)?;

    let decoder_src = decoder
        .static_pad("src")
        .ok_or_else(|| MediaError::Pipeline("video decoder has no src pad".to_owned()))?;
    let probe_shared = shared.clone();
    decoder_src.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        if info.buffer().is_some() {
            probe_shared.record_video_buffer(pad);
        }
        gst::PadProbeReturn::Ok
    });

    let queue_sink = queue
        .static_pad("sink")
        .ok_or_else(|| MediaError::Pipeline("video queue has no sink pad".to_owned()))?;
    pad.link(&queue_sink)
        .map_err(|error| MediaError::Pipeline(format!("link demux to video queue: {error}")))?;
    activate_branch(&elements)?;
    tracing::info!(pad = %tag, "receiver video branch attached");
    Ok(())
}

fn build_audio_branch(
    pipeline: &gst::Pipeline,
    pad: &gst::Pad,
    shared: &Arc<SharedState>,
    output: ReceiverOutput,
) -> Result<(), MediaError> {
    let tag = pad.name();
    let queue = gst::ElementFactory::make("queue")
        .name(format!("audio-queue-{tag}"))
        .property("max-size-buffers", QUEUE_MAX_BUFFERS)
        .property("max-size-bytes", QUEUE_MAX_BYTES)
        .property("max-size-time", QUEUE_MAX_TIME_NS)
        .build()
        .map_err(|error| MediaError::Pipeline(format!("create audio queue: {error}")))?;
    let parse = make_simple("aacparse", &format!("audio-parse-{tag}"))?;
    let decoder = make_decoder(&["avdec_aac", "faad"], &format!("audio-decode-{tag}"))?;
    let convert = make_simple("audioconvert", &format!("audio-convert-{tag}"))?;
    let resample = make_simple("audioresample", &format!("audio-resample-{tag}"))?;
    let sink = make_sink(
        audio_sink_name(output),
        &format!("audio-sink-{tag}"),
        output,
    )?;
    let elements = [&queue, &parse, &decoder, &convert, &resample, &sink];
    add_branch(pipeline, &elements)?;

    let decoder_src = decoder
        .static_pad("src")
        .ok_or_else(|| MediaError::Pipeline("audio decoder has no src pad".to_owned()))?;
    let probe_shared = shared.clone();
    decoder_src.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
        if info.buffer().is_some() {
            probe_shared.record_audio_buffer(pad);
        }
        gst::PadProbeReturn::Ok
    });

    let queue_sink = queue
        .static_pad("sink")
        .ok_or_else(|| MediaError::Pipeline("audio queue has no sink pad".to_owned()))?;
    pad.link(&queue_sink)
        .map_err(|error| MediaError::Pipeline(format!("link demux to audio queue: {error}")))?;
    activate_branch(&elements)?;
    tracing::info!(pad = %tag, "receiver audio branch attached");
    Ok(())
}

fn run_feeder(appsrc: AppSrc, mut feed_rx: mpsc::Receiver<Vec<u8>>, shared: Arc<SharedState>) {
    let mut failed = false;
    while let Some(chunk) = feed_rx.blocking_recv() {
        let mut buffer = match gst::Buffer::with_size(chunk.len()) {
            Ok(buffer) => buffer,
            Err(error) => {
                shared.set_error(format!("GStreamer buffer allocation failed: {error}"));
                failed = true;
                break;
            }
        };
        {
            let Some(buffer_ref) = buffer.get_mut() else {
                shared.set_error("GStreamer buffer is not writable".to_owned());
                failed = true;
                break;
            };
            match buffer_ref.map_writable() {
                Ok(mut map) => map.as_mut_slice().copy_from_slice(&chunk),
                Err(error) => {
                    shared.set_error(format!("GStreamer buffer map failed: {error}"));
                    failed = true;
                    break;
                }
            }
        }
        match appsrc.push_buffer(buffer) {
            Ok(_) => {}
            Err(gst::FlowError::Flushing) => {
                failed = true;
                break;
            }
            Err(error) => {
                shared.set_error(format!("GStreamer appsrc push failed: {error:?}"));
                failed = true;
                break;
            }
        }
    }
    if !failed {
        if let Err(error) = appsrc.end_of_stream() {
            if error != gst::FlowError::Flushing {
                tracing::debug!(error = ?error, "appsrc end_of_stream returned an error");
            }
        }
    }
}

enum ReceiveOutcome {
    Stopped,
    Ended,
    FeedClosed,
}

async fn run_transport(
    settings: TransportSettings,
    feed_tx: mpsc::Sender<Vec<u8>>,
    shared: Arc<SharedState>,
    stop: watch::Receiver<bool>,
) -> Result<(), TransportError> {
    match settings.role() {
        TransportRole::Listener => run_listener(settings, feed_tx, shared, stop).await,
        TransportRole::Caller => run_caller(settings, feed_tx, shared, stop).await,
    }
}

async fn run_listener(
    settings: TransportSettings,
    feed_tx: mpsc::Sender<Vec<u8>>,
    shared: Arc<SharedState>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), TransportError> {
    let mut listener = TransportListener::bind(&settings).await?;
    tracing::info!(local = %listener.local_addr(), "receiver SRT listener bound");
    loop {
        if *stop.borrow() {
            return Ok(());
        }
        let accepted = tokio::select! {
            _ = stop.changed() => return Ok(()),
            result = listener.accept() => result,
        };
        let connection = match accepted {
            Ok(connection) => connection,
            Err(error) => {
                tracing::warn!(error = %error, "receiver SRT accept failed");
                return Err(error);
            }
        };
        tracing::info!(peer = %connection.peer_addr(), "receiver accepted SRT caller");
        match receive_connection(connection, &feed_tx, &shared, &mut stop).await {
            ReceiveOutcome::Stopped => return Ok(()),
            ReceiveOutcome::Ended => {
                tracing::info!("receiver SRT connection ended; waiting for next caller");
            }
            ReceiveOutcome::FeedClosed => {
                tracing::debug!("receiver feed closed; stopping transport");
                return Ok(());
            }
        }
    }
}

async fn run_caller(
    settings: TransportSettings,
    feed_tx: mpsc::Sender<Vec<u8>>,
    shared: Arc<SharedState>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), TransportError> {
    loop {
        if *stop.borrow() {
            return Ok(());
        }
        let connect = TransportConnection::connect_with_reconnect(&settings);
        tokio::pin!(connect);
        let result = tokio::select! {
            _ = stop.changed() => return Ok(()),
            result = &mut connect => result,
        };
        let connection = match result {
            Ok((connection, attempts)) => {
                tracing::info!(
                    attempts,
                    peer = %connection.peer_addr(),
                    "receiver SRT caller connected"
                );
                connection
            }
            Err(error) => {
                tracing::warn!(error = %error, "receiver SRT connect failed");
                return Err(error);
            }
        };
        match receive_connection(connection, &feed_tx, &shared, &mut stop).await {
            ReceiveOutcome::Stopped => return Ok(()),
            ReceiveOutcome::Ended => {
                tracing::info!("receiver SRT connection ended; reconnecting");
            }
            ReceiveOutcome::FeedClosed => {
                tracing::debug!("receiver feed closed; stopping transport");
                return Ok(());
            }
        }
    }
}

async fn receive_connection(
    mut connection: TransportConnection,
    feed_tx: &mpsc::Sender<Vec<u8>>,
    shared: &Arc<SharedState>,
    stop: &mut watch::Receiver<bool>,
) -> ReceiveOutcome {
    let outcome = loop {
        if *stop.borrow() {
            break ReceiveOutcome::Stopped;
        }
        let next = tokio::select! {
            _ = stop.changed() => break ReceiveOutcome::Stopped,
            result = connection.recv() => result,
        };
        match next {
            Ok(Some(bytes)) => {
                shared.update_transport_stats(connection.stats());
                let sent = tokio::select! {
                    _ = stop.changed() => None,
                    result = feed_tx.send(bytes) => Some(result.is_ok()),
                };
                match sent {
                    None => break ReceiveOutcome::Stopped,
                    Some(false) => break ReceiveOutcome::FeedClosed,
                    Some(true) => {}
                }
            }
            Ok(None) => {
                tracing::info!(peer = %connection.peer_addr(), "SRT peer ended the stream");
                break ReceiveOutcome::Ended;
            }
            Err(error) => {
                tracing::warn!(peer = %connection.peer_addr(), error = %error, "receiver SRT receive failed");
                break ReceiveOutcome::Ended;
            }
        }
    };
    shared.update_transport_stats(connection.stats());
    let _ = tokio::time::timeout(Duration::from_millis(500), connection.close()).await;
    outcome
}
