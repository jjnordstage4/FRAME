//! Integration tests for real SRT caller/listener connections on loopback.

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use frame_core::TransportRole;
use frame_transport::{
    ConnectionState, ReconnectPolicy, SrtSettings, TransportConnection, TransportError,
    TransportListener, TransportSettings,
};

fn listener(address: Ipv4Addr, port: u16) -> TransportSettings {
    TransportSettings::Srt(SrtSettings {
        role: TransportRole::Listener,
        address,
        port,
        latency: Duration::from_millis(120),
        connect_timeout: Duration::from_millis(500),
        peer_idle_timeout: Duration::from_millis(3_000),
        reconnect: ReconnectPolicy::default(),
    })
}

fn caller(port: u16, connect_timeout: Duration, reconnect: ReconnectPolicy) -> TransportSettings {
    TransportSettings::Srt(SrtSettings {
        role: TransportRole::Caller,
        address: Ipv4Addr::LOCALHOST,
        port,
        latency: Duration::from_millis(120),
        connect_timeout,
        peer_idle_timeout: Duration::from_millis(3_000),
        reconnect,
    })
}

fn free_udp_port() -> u16 {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind temporary UDP socket");
    socket.local_addr().expect("temporary local address").port()
}

fn ffmpeg_binary() -> std::ffi::OsString {
    std::env::var_os("FRAME_FFMPEG").unwrap_or_else(|| std::ffi::OsString::from("ffmpeg"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn caller_and_listener_exchange_payloads_and_report_stats() {
    let mut srt_listener = TransportListener::bind(&listener(Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind listener");
    let port = srt_listener.local_addr().port();
    assert_ne!(port, 0);

    let caller_task = tokio::spawn(async move {
        let settings = caller(port, Duration::from_millis(500), ReconnectPolicy::default());
        let (mut connection, attempts) = TransportConnection::connect_with_reconnect(&settings)
            .await
            .expect("caller should connect on the first attempt");
        assert_eq!(attempts, 1);
        assert_eq!(connection.state(), ConnectionState::Connected);
        assert_eq!(connection.max_payload(), 1456);

        let oversized = vec![0u8; connection.max_payload() + 1];
        let error = match connection.send(&oversized).await {
            Ok(()) => panic!("oversized payload must fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, TransportError::PayloadTooLarge { .. }),
            "unexpected error: {error}"
        );

        for index in 0..20u32 {
            let mut payload = vec![0u8; 1316];
            payload[..4].copy_from_slice(&index.to_be_bytes());
            for (offset, byte) in payload.iter_mut().enumerate().skip(4) {
                *byte = ((index as usize + offset) % 251) as u8;
            }
            connection.send(&payload).await.expect("send payload");
        }

        let reply = connection
            .recv()
            .await
            .expect("receive reply")
            .expect("reply must be present");
        assert_eq!(reply, b"frame-ack");

        let stats = connection.stats();
        assert!(stats.packets_sent >= 20, "sender stats: {stats:?}");
        assert!(stats.bytes_sent >= 20 * 1316, "sender stats: {stats:?}");
        assert!(stats.packets_received >= 1, "sender stats: {stats:?}");
        assert!(stats.bytes_received >= 9, "sender stats: {stats:?}");

        connection.close().await.expect("close caller");
    });

    let mut accepted = tokio::time::timeout(Duration::from_secs(5), srt_listener.accept())
        .await
        .expect("accept timed out")
        .expect("accept caller");
    assert_eq!(accepted.peer_addr().ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));

    for index in 0..20u32 {
        let message = tokio::time::timeout(Duration::from_secs(5), accepted.recv())
            .await
            .expect("receive timed out")
            .expect("receive payload")
            .expect("stream must stay open");
        assert_eq!(message.len(), 1316);
        assert_eq!(&message[..4], &index.to_be_bytes());
        for (offset, byte) in message.iter().enumerate().skip(4) {
            assert_eq!(*byte, ((index as usize + offset) % 251) as u8);
        }
    }

    accepted.send(b"frame-ack").await.expect("send reply");
    let end = tokio::time::timeout(Duration::from_secs(5), accepted.recv())
        .await
        .expect("receive end of stream timed out")
        .expect("receive end of stream");
    assert!(end.is_none(), "clean EOF expected after caller close");
    assert_eq!(accepted.state(), ConnectionState::Disconnected);

    let listener_stats = accepted.stats();
    assert!(
        listener_stats.packets_received >= 20,
        "listener stats: {listener_stats:?}"
    );
    assert!(listener_stats.bytes_received >= 20 * 1316);
    assert!(listener_stats.packets_sent >= 1);
    assert!(
        listener_stats.negotiated_latency_micros >= 120_000,
        "listener stats: {listener_stats:?}"
    );

    caller_task.await.expect("caller task must not panic");
}

#[tokio::test]
async fn connect_times_out_without_listener() {
    let port = free_udp_port();
    let settings = caller(
        port,
        Duration::from_millis(200),
        ReconnectPolicy {
            initial_backoff: Duration::from_millis(20),
            max_backoff: Duration::from_millis(40),
            max_attempts: 1,
        },
    );
    let started = Instant::now();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        TransportConnection::connect(&settings),
    )
    .await
    .expect("connect should finish");
    let error = match result {
        Ok(_) => panic!("connect must fail without a listener"),
        Err(error) => error,
    };
    assert!(
        matches!(error, TransportError::ConnectTimeout { .. }),
        "unexpected error: {error}"
    );
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[tokio::test]
async fn reconnect_policy_exhausts_attempts() {
    let port = free_udp_port();
    let settings = caller(
        port,
        Duration::from_millis(80),
        ReconnectPolicy {
            initial_backoff: Duration::from_millis(15),
            max_backoff: Duration::from_millis(30),
            max_attempts: 3,
        },
    );
    let result = tokio::time::timeout(
        Duration::from_secs(10),
        TransportConnection::connect_with_reconnect(&settings),
    )
    .await
    .expect("reconnect loop should finish");
    let error = match result {
        Ok(_) => panic!("connect must fail without a listener"),
        Err(error) => error,
    };
    match error {
        TransportError::ReconnectExhausted {
            attempts,
            last_error,
        } => {
            assert_eq!(attempts, 3);
            assert!(
                last_error.contains("timed out"),
                "unexpected last error: {last_error}"
            );
        }
        other => panic!("expected ReconnectExhausted, got: {other}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn caller_retries_until_listener_starts() {
    let port = free_udp_port();
    let settings = caller(
        port,
        Duration::from_millis(120),
        ReconnectPolicy {
            initial_backoff: Duration::from_millis(30),
            max_backoff: Duration::from_millis(60),
            max_attempts: 30,
        },
    );

    let caller_task =
        tokio::spawn(async move { TransportConnection::connect_with_reconnect(&settings).await });

    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut srt_listener = TransportListener::bind(&listener(Ipv4Addr::LOCALHOST, port))
        .await
        .expect("bind listener on chosen port");
    let mut accepted = tokio::time::timeout(Duration::from_secs(5), srt_listener.accept())
        .await
        .expect("accept timed out")
        .expect("accept caller");

    let joined = tokio::time::timeout(Duration::from_secs(5), caller_task)
        .await
        .expect("caller task timed out")
        .expect("caller task must not panic");
    let (mut connection, attempts) = joined.expect("caller should eventually connect");
    assert!(attempts >= 2, "expected at least one retry, got {attempts}");
    assert_eq!(connection.state(), ConnectionState::Connected);

    connection.send(b"retried").await.expect("send after retry");
    let message = tokio::time::timeout(Duration::from_secs(5), accepted.recv())
        .await
        .expect("receive timed out")
        .expect("receive payload")
        .expect("stream must stay open");
    assert_eq!(message, b"retried");
    connection.close().await.expect("close caller");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn caller_reconnects_after_peer_closes() {
    let mut srt_listener = TransportListener::bind(&listener(Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind listener");
    let port = srt_listener.local_addr().port();
    let settings = caller(
        port,
        Duration::from_millis(300),
        ReconnectPolicy {
            initial_backoff: Duration::from_millis(20),
            max_backoff: Duration::from_millis(40),
            max_attempts: 5,
        },
    );

    let mut first_caller = TransportConnection::connect(&settings)
        .await
        .expect("first connect");
    let mut first_accepted = tokio::time::timeout(Duration::from_secs(5), srt_listener.accept())
        .await
        .expect("accept timed out")
        .expect("accept first caller");
    first_caller.send(b"before").await.expect("send before");
    let before = tokio::time::timeout(Duration::from_secs(5), first_accepted.recv())
        .await
        .expect("receive timed out")
        .expect("receive before")
        .expect("payload present");
    assert_eq!(before, b"before");

    first_accepted
        .close()
        .await
        .expect("close first connection");

    let closed = tokio::time::timeout(Duration::from_secs(5), first_caller.recv())
        .await
        .expect("receive close timed out")
        .expect("receive close");
    assert!(closed.is_none(), "expected clean end of stream");
    assert_eq!(first_caller.state(), ConnectionState::Disconnected);

    let (mut second_caller, attempts) = TransportConnection::connect_with_reconnect(&settings)
        .await
        .expect("reconnect after peer close");
    assert_eq!(attempts, 1);
    let mut second_accepted = tokio::time::timeout(Duration::from_secs(5), srt_listener.accept())
        .await
        .expect("accept timed out")
        .expect("accept second caller");
    second_caller.send(b"after").await.expect("send after");
    let after = tokio::time::timeout(Duration::from_secs(5), second_accepted.recv())
        .await
        .expect("receive timed out")
        .expect("receive after")
        .expect("payload present");
    assert_eq!(after, b"after");
    second_caller.close().await.expect("close second caller");
}

#[tokio::test]
async fn listener_reports_bind_failure() {
    let unreachable = Ipv4Addr::new(192, 0, 2, 1);
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        TransportListener::bind(&listener(unreachable, 0)),
    )
    .await
    .expect("bind should finish");
    let error = match result {
        Ok(_) => panic!("binding to a non-local address must fail"),
        Err(error) => error,
    };
    assert!(
        matches!(error, TransportError::Bind { .. }),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn role_mismatch_is_rejected() {
    let result = TransportConnection::connect(&listener(Ipv4Addr::LOCALHOST, 9000)).await;
    assert!(
        matches!(result, Err(TransportError::InvalidSettings(_))),
        "listener settings must not connect as caller"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg with libsrt; set FRAME_FFMPEG and run with --ignored"]
async fn ffmpeg_caller_streams_mpegts_to_listener() {
    use std::process::{Command, Stdio};

    let mut srt_listener = TransportListener::bind(&listener(Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind listener");
    let port = srt_listener.local_addr().port();
    let url = format!("srt://127.0.0.1:{port}?mode=caller&latency=120&timeout=5000000");
    let child = Command::new(ffmpeg_binary())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "mpegts",
            &url,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ffmpeg caller");

    let mut accepted = tokio::time::timeout(Duration::from_secs(15), srt_listener.accept())
        .await
        .expect("accept timed out")
        .expect("accept ffmpeg caller");

    let mut stream = Vec::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(15), accepted.recv())
            .await
            .expect("receive timed out");
        match next.expect("receive failed") {
            Some(bytes) => stream.extend_from_slice(&bytes),
            None => break,
        }
    }

    let output = child.wait_with_output().expect("wait for ffmpeg caller");
    assert!(
        output.status.success(),
        "ffmpeg caller failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stream.len() > 10_000,
        "received only {} bytes",
        stream.len()
    );
    assert_eq!(
        stream.len() % 188,
        0,
        "MPEG-TS length {} is not a multiple of 188",
        stream.len()
    );
    let (packets, remainder) = stream.as_chunks::<188>();
    assert!(remainder.is_empty(), "MPEG-TS stream has remainder bytes");
    for (index, packet) in packets.iter().enumerate() {
        assert_eq!(
            packet[0], 0x47,
            "missing MPEG-TS sync byte in packet {index}"
        );
    }
    let stats = accepted.stats();
    assert!(stats.packets_received > 0);
    assert!(stats.bytes_received as usize >= stream.len());
    assert!(
        stats.negotiated_latency_micros >= 120_000,
        "stats: {stats:?}"
    );
    assert_eq!(accepted.state(), ConnectionState::Disconnected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires ffmpeg with libsrt; set FRAME_FFMPEG and run with --ignored"]
async fn caller_streams_mpegts_to_ffmpeg_listener() {
    use std::process::{Command, Stdio};

    let ffmpeg = ffmpeg_binary();
    let media = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "mpegts",
            "-",
        ])
        .output()
        .expect("generate MPEG-TS with ffmpeg");
    assert!(
        media.status.success(),
        "ffmpeg encode failed: {}",
        String::from_utf8_lossy(&media.stderr)
    );
    let stream = media.stdout;
    assert!(!stream.is_empty(), "ffmpeg produced no MPEG-TS bytes");
    assert_eq!(stream.len() % 188, 0, "generated MPEG-TS is not aligned");

    let port = free_udp_port();
    let url = format!("srt://127.0.0.1:{port}?mode=listener&latency=120&timeout=5000000");
    let child = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            &url,
            "-f",
            "null",
            "-",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ffmpeg listener");

    let settings = caller(
        port,
        Duration::from_millis(300),
        ReconnectPolicy {
            initial_backoff: Duration::from_millis(50),
            max_backoff: Duration::from_millis(200),
            max_attempts: 100,
        },
    );
    let (mut connection, attempts) = tokio::time::timeout(
        Duration::from_secs(15),
        TransportConnection::connect_with_reconnect(&settings),
    )
    .await
    .expect("connect timed out")
    .expect("caller should connect to ffmpeg listener");
    let _ = attempts;
    tokio::time::sleep(Duration::from_millis(150)).await;

    for chunk in stream.chunks(1316) {
        connection.send(chunk).await.expect("send MPEG-TS chunk");
    }
    // Let the SRT sender flush queued packets before the graceful shutdown.
    tokio::time::sleep(Duration::from_millis(750)).await;
    connection.close().await.expect("close caller");

    let output = tokio::time::timeout(
        Duration::from_secs(20),
        tokio::task::spawn_blocking(move || child.wait_with_output()),
    )
    .await
    .expect("ffmpeg listener exit timed out")
    .expect("wait task")
    .expect("wait for ffmpeg listener");
    assert!(
        output.status.success(),
        "ffmpeg listener failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
