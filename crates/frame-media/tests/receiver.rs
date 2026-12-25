//! End-to-end receiver tests: real SRT loopback connections carry an
//! H.264/AAC MPEG-TS fixture into the GStreamer receiver pipeline.

use std::net::{Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use frame_core::{FrameConfig, TransportRole};
use frame_media::{MediaError, ReceiverOutput, ReceiverPipeline, ReceiverStats};
use frame_transport::{
    ReconnectPolicy, SrtSettings, TransportConnection, TransportError, TransportListener,
    TransportSettings,
};

/// Two seconds of 320x180 30 fps H.264 video and 48 kHz mono AAC audio in
/// MPEG-TS format. Generated with FFmpeg testsrc/sine sources; see
/// tests/fixtures/README.md.
const FIXTURE: &[u8] = include_bytes!("fixtures/receiver_2s.ts");

fn free_udp_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("bind temporary UDP socket");
    socket.local_addr().expect("temporary local address").port()
}

fn receiver_config(role: TransportRole, port: u16) -> FrameConfig {
    let mut config = FrameConfig::default();
    config.transport.role = role;
    config.transport.address = Ipv4Addr::LOCALHOST.into();
    config.transport.port = port;
    config.transport.latency_ms = 80;
    config.transport.connect_timeout_ms = 250;
    config.transport.peer_idle_timeout_ms = 5000;
    config.transport.reconnect_initial_ms = 50;
    config.transport.reconnect_max_ms = 100;
    config.transport.reconnect_max_attempts = 100;
    config.validate().expect("test config must be valid");
    config
}

fn sender_caller_settings(port: u16) -> TransportSettings {
    TransportSettings::Srt(SrtSettings {
        role: TransportRole::Caller,
        address: Ipv4Addr::LOCALHOST,
        port,
        latency: Duration::from_millis(80),
        connect_timeout: Duration::from_millis(250),
        peer_idle_timeout: Duration::from_millis(5000),
        reconnect: ReconnectPolicy {
            initial_backoff: Duration::from_millis(50),
            max_backoff: Duration::from_millis(100),
            max_attempts: 100,
        },
    })
}

fn sender_listener_settings(port: u16) -> TransportSettings {
    TransportSettings::Srt(SrtSettings {
        role: TransportRole::Listener,
        address: Ipv4Addr::LOCALHOST,
        port,
        latency: Duration::from_millis(80),
        connect_timeout: Duration::from_millis(250),
        peer_idle_timeout: Duration::from_millis(5000),
        reconnect: ReconnectPolicy::default(),
    })
}

async fn send_fixture(connection: &mut TransportConnection) {
    for chunk in FIXTURE.chunks(1316) {
        connection.send(chunk).await.expect("send fixture chunk");
    }
    // Let the SRT sender flush queued packets before the graceful shutdown.
    tokio::time::sleep(Duration::from_millis(400)).await;
}

fn wait_for_decode(receiver: &mut ReceiverPipeline) -> ReceiverStats {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let stats = receiver.stats();
        if let Some(error) = &stats.error {
            panic!("receiver error: {error}");
        }
        if stats.video_frames >= 10
            && stats.audio_buffers >= 1
            && stats.transport.bytes_received >= FIXTURE.len() as u64
        {
            return stats;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for decoded media: {stats:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn assert_decoded(stats: &ReceiverStats) {
    assert!(
        stats.video_frames >= 10,
        "expected decoded video frames, got {}",
        stats.video_frames
    );
    assert!(
        stats.audio_buffers >= 1,
        "expected decoded audio buffers, got {}",
        stats.audio_buffers
    );
    assert_eq!(stats.video_width, Some(320));
    assert_eq!(stats.video_height, Some(180));
    assert_eq!(stats.audio_sample_rate, Some(48000));
    assert_eq!(stats.audio_channels, Some(1));
    assert!(
        stats.transport.bytes_received >= FIXTURE.len() as u64,
        "SRT stats: {:?}",
        stats.transport
    );
    assert!(stats.error.is_none(), "receiver error: {:?}", stats.error);
}

#[test]
fn receiver_listener_decodes_mpegts_from_srt_caller() {
    let port = free_udp_port();
    let config = receiver_config(TransportRole::Listener, port);
    let mut receiver =
        ReceiverPipeline::new(&config, ReceiverOutput::Null).expect("build receiver");
    receiver.start().expect("start receiver");

    let sender = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("sender runtime");
        runtime.block_on(async move {
            let settings = sender_caller_settings(port);
            let (mut connection, _attempts) = tokio::time::timeout(
                Duration::from_secs(10),
                TransportConnection::connect_with_reconnect(&settings),
            )
            .await
            .expect("sender connect timed out")
            .expect("sender connect");
            send_fixture(&mut connection).await;
            connection.close().await.expect("close sender");
        });
    });

    let stats = wait_for_decode(&mut receiver);
    sender.join().expect("sender thread");
    let final_stats = receiver.stop().expect("stop receiver");
    assert_decoded(&stats);
    assert_decoded(&final_stats);
}

#[test]
fn receiver_caller_retries_and_decodes_from_srt_listener() {
    let port = free_udp_port();
    let config = receiver_config(TransportRole::Caller, port);
    let mut receiver =
        ReceiverPipeline::new(&config, ReceiverOutput::Null).expect("build receiver");
    receiver.start().expect("start receiver");

    let sender = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("sender runtime");
        runtime.block_on(async move {
            // Bind late so the receiver has to retry its caller connection.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let mut listener = TransportListener::bind(&sender_listener_settings(port))
                .await
                .expect("bind sender listener");
            let mut connection = tokio::time::timeout(Duration::from_secs(10), listener.accept())
                .await
                .expect("accept timed out")
                .expect("accept receiver");
            send_fixture(&mut connection).await;
            connection.close().await.expect("close sender connection");
        });
    });

    let stats = wait_for_decode(&mut receiver);
    sender.join().expect("sender thread");
    let final_stats = receiver.stop().expect("stop receiver");
    assert_decoded(&stats);
    assert_decoded(&final_stats);
}

#[test]
fn receiver_rejects_ipv6_transport_configuration() {
    let mut config = FrameConfig::default();
    config.transport.role = TransportRole::Listener;
    config.transport.address = "::1".parse().expect("IPv6 address");
    config.transport.port = 9000;
    config.validate().expect("IPv6 is schema-valid");
    let result = ReceiverPipeline::new(&config, ReceiverOutput::Null);
    assert!(
        matches!(
            result,
            Err(MediaError::Transport(
                TransportError::UnsupportedAddressFamily(_)
            ))
        ),
        "expected unsupported address family error"
    );
}

#[test]
fn capability_probe_detects_receiver_components() {
    let probe = frame_media::probe_capabilities(false, ReceiverOutput::Null);
    assert!(
        probe.media_engine,
        "required GStreamer receiver elements are missing"
    );
    assert!(probe.srt_transport, "SRT listener bind failed");
}

#[test]
fn receiver_rejects_invalid_lifecycle_transitions() {
    let port = free_udp_port();
    let config = receiver_config(TransportRole::Listener, port);
    let mut receiver =
        ReceiverPipeline::new(&config, ReceiverOutput::Null).expect("build receiver");
    assert!(matches!(receiver.stop(), Err(MediaError::NotRunning)));
    receiver.start().expect("start receiver");
    assert!(matches!(receiver.start(), Err(MediaError::AlreadyRunning)));
    let stats = receiver.stop().expect("stop receiver");
    assert!(matches!(receiver.stop(), Err(MediaError::NotRunning)));
    assert_eq!(stats.video_frames, 0);
}
