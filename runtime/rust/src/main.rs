//! `frame-runtime`: the GUI-independent entry point for FRAME.
//!
//! M1 status: this binary loads and validates configuration, initializes
//! structured logging, and runs the runtime lifecycle. M2 adds the native C++
//! probe. It does not open a network connection or start media pipelines yet.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use frame_core::{init_logging, ApplicationMode, FrameConfig, Runtime};
use frame_native::NativeContext;

/// GUI-independent FRAME runtime (M1 foundation).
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

    let mut runtime = Runtime::new(config)?;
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

    let capabilities = runtime.capabilities();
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

    runtime.stop()?;
    Ok(())
}
