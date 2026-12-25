//! End-to-end test of the optional Go helper.
//!
//! The test needs a Go toolchain. It skips with a message when `go` is not
//! found so the Rust runtime and tests still work without the optional Go
//! component. Set `FRAME_GO` to point at a specific Go executable.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use frame_ipc::{GoNetprobe, TcpCheckParams};

fn find_go() -> Option<String> {
    let go = std::env::var("FRAME_GO").unwrap_or_else(|_| "go".to_owned());
    let output = Command::new(&go).arg("version").output().ok()?;
    output.status.success().then_some(go)
}

fn build_helper(go: &str) -> PathBuf {
    let service_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../services/go/netprobe");
    let tmp_dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(tmp_dir).expect("create target tmp dir");
    let binary = tmp_dir.join(format!("frame-netprobe{}", std::env::consts::EXE_SUFFIX));

    let output = Command::new(go)
        .arg("build")
        .arg("-o")
        .arg(&binary)
        .arg(".")
        .current_dir(&service_dir)
        .output()
        .expect("run go build");
    assert!(
        output.status.success(),
        "go build failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    binary
}

#[test]
fn rust_communicates_with_optional_go_helper() {
    let Some(go) = find_go() else {
        eprintln!(
            "skipping Rust/Go communication test: Go toolchain not found \
             (set FRAME_GO to override)"
        );
        return;
    };
    let binary = build_helper(&go);

    let mut probe = GoNetprobe::spawn(binary.as_os_str()).expect("spawn frame-netprobe");

    let pong = probe.ping("frame-m2").expect("ping helper");
    assert_eq!(pong.nonce, "frame-m2");
    assert_eq!(pong.service, "frame-netprobe");
    assert_eq!(pong.version, "0.1.0");

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().expect("listener address").port();
    let check = probe
        .tcp_check(&TcpCheckParams {
            address: "127.0.0.1".to_owned(),
            port,
            timeout_ms: 1000,
        })
        .expect("tcp_check must succeed");
    assert!(
        check.reachable,
        "loopback listener must be reachable: {check:?}"
    );
    drop(listener);

    probe.shutdown().expect("helper shuts down cleanly");
}
