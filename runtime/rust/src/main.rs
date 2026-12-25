//! `frame-runtime`: the GUI-independent entry point for FRAME.
//!
//! The binary loads and validates configuration, probes the native component
//! and local media capabilities, and runs the runtime lifecycle. With
//! `--receive` it starts the M4 receiver pipeline (SRT input, MPEG-TS demux,
//! H.264/AAC decode, display and audio playback) until Ctrl+C or an error.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Parser;
use frame_core::{init_logging, ApplicationMode, CapabilityStatus, FrameConfig, Runtime};
use frame_media::{probe_capabilities, ReceiverOutput, ReceiverPipeline};
use frame_native::NativeContext;

/// GUI-independent FRAME runtime (M4 receiver MVP).
#[derive(Debug, Parser)]
#[command(name = "frame-runtime", version, about)]
struct Cli {
    /// Path to a TOML configuration file. Built-in defaults are used when omitted.
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// Override the configured application mode.
    #[arg(long, value_name = "MODE")]
    mode: Option<ApplicationMode>,

    /// Run without the desktop interface.
    #[arg(long)]
    headless: bool,

    /// Validate the configuration and exit without starting the runtime.
    #[arg(long)]
    check: bool,

    /// Run the receiver media pipeline until it ends, fails, or receives Ctrl+C.
    #[arg(long)]
    receive: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("frame-runtime: error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let mut config = match cli.config {
        Some(path) => FrameConfig::load(path)?,
        None => FrameConfig::default(),
    };

    if let Some(mode) = cli.mode {
        config.runtime.mode = mode;
    }
    if cli.headless {
        config.runtime.headless = true;
    }
    config.validate()?;

    if cli.check {
        println!(
            "configuration ok: mode={}, headless={}",
            config.runtime.effective_mode(),
            config.runtime.is_headless()
        );
        return Ok(());
    }

    init_logging(config.application.log_level)?;

    let native = NativeContext::new()?;
    let native_backend = frame_native::backend_name()?;

    let mut runtime = Runtime::new(config.clone())?;
    runtime.start()?;

    let status = runtime.status();
    println!(
        "FRAME runtime {} | mode={} | state={} | headless={}",
        status.version, status.mode, status.state, status.headless
    );
    println!(
        "native | backend={native_backend} | abi={}",
        native.abi_version()
    );

    let output = receiver_output(&config);
    let probe = probe_capabilities(config.audio.enabled, output);
    let mut capabilities = runtime.capabilities();
    if probe.media_engine {
        capabilities.media_engine = CapabilityStatus::Available;
    }
    if probe.srt_transport {
        capabilities.srt_transport = CapabilityStatus::Available;
    }
    let modes = capabilities
        .modes
        .iter()
        .map(|mode| mode.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "capabilities | modes=[{modes}] | media_engine={} | srt_transport={} | hardware_acceleration={}",
        capabilities.media_engine, capabilities.srt_transport, capabilities.hardware_acceleration
    );

    let receive_result = if cli.receive {
        run_receiver(&config, output)
    } else {
        Ok(())
    };
    let stop_result = runtime.stop();
    match (receive_result, stop_result) {
        (Err(error), _) => Err(error),
        (Ok(()), Err(error)) => Err(error.into()),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn run_receiver(
    config: &FrameConfig,
    output: ReceiverOutput,
) -> Result<(), Box<dyn std::error::Error>> {
    ensure_receiver_mode(config)?;
    let mut receiver = ReceiverPipeline::new(config, output)?;
    receiver.start()?;
    println!(
        "receiver | started | role={:?} | address={} | port={} | audio={} | output={}",
        config.transport.role,
        config.transport.address,
        config.transport.port,
        config.audio.enabled,
        if output == ReceiverOutput::Null {
            "null"
        } else {
            "display+audio"
        }
    );

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let run_result: Result<(), Box<dyn std::error::Error>> = runtime.block_on(async {
        let ctrl_c = tokio::signal::ctrl_c();
        tokio::pin!(ctrl_c);
        let mut last_report = Instant::now();
        loop {
            let stats = receiver.stats();
            if let Some(error) = &stats.error {
                return Err(std::io::Error::other(error.clone()).into());
            }
            if stats.eos {
                println!("receiver | end of stream");
                break;
            }
            if last_report.elapsed() >= Duration::from_secs(1) {
                println!(
                    "receiver | video_frames={} | audio_buffers={} | srt_packets={} | srt_bytes={}",
                    stats.video_frames,
                    stats.audio_buffers,
                    stats.transport.packets_received,
                    stats.transport.bytes_received
                );
                last_report = Instant::now();
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                result = &mut ctrl_c => {
                    result?;
                    println!("receiver | interrupt received");
                    break;
                }
            }
        }
        Ok(())
    });

    let final_stats = receiver.stop()?;
    println!(
        "receiver | stopped | video_frames={} | audio_buffers={} | srt_packets={} | srt_bytes={}",
        final_stats.video_frames,
        final_stats.audio_buffers,
        final_stats.transport.packets_received,
        final_stats.transport.bytes_received
    );
    run_result
}

fn receiver_output(config: &FrameConfig) -> ReceiverOutput {
    if config.runtime.is_headless() {
        ReceiverOutput::Null
    } else {
        ReceiverOutput::DisplayAndAudio
    }
}

fn ensure_receiver_mode(config: &FrameConfig) -> Result<(), Box<dyn std::error::Error>> {
    if config.runtime.mode == ApplicationMode::Sender {
        return Err("receiver pipeline cannot run in sender mode".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receiver_output_follows_headless_setting() {
        let mut config = FrameConfig::default();
        assert_eq!(receiver_output(&config), ReceiverOutput::DisplayAndAudio);
        config.runtime.headless = true;
        assert_eq!(receiver_output(&config), ReceiverOutput::Null);
    }

    #[test]
    fn sender_mode_is_rejected_for_receiver_pipeline() {
        let mut config = FrameConfig::default();
        config.runtime.mode = ApplicationMode::Sender;
        assert!(ensure_receiver_mode(&config).is_err());
        config.runtime.headless = true;
        assert!(
            ensure_receiver_mode(&config).is_err(),
            "headless must not hide sender mode"
        );
        config.runtime.mode = ApplicationMode::Combined;
        assert!(ensure_receiver_mode(&config).is_ok());
    }
}
