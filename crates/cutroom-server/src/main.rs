//! `cutroom`: `cutroom serve` runs the web build from `CUTROOM_*` variables; `cutroom services` checks the suite
//! services as the settings have them; `cutroom transcribe ...` is the engine's transcription adapter. The engine calls the adapter with whisper.cpp's flags and no subcommand
//! (`cutroom -m ... -f ...`), so arguments that start with `-` also mean `transcribe`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use cutroom_core::Config;
use cutroom_engine::transcribe;
use cutroom_server::auth::{GATE_LOGOUT_URL_VAR, GATE_SECRET_FILE_VAR, Gate};
use tokio::net::TcpListener;

fn usage() -> ExitCode {
    eprintln!(
        "usage: cutroom serve | cutroom services | \
         cutroom transcribe -f INPUT.wav -of PREFIX -m CONFIG.json [whisper.cpp flags]"
    );
    ExitCode::from(2)
}

async fn shutdown_signal() {
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::warn!(error = %e, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    // Windows has no SIGTERM; a service stop or console close arrives as Ctrl-C there.
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        r = tokio::signal::ctrl_c() => if let Err(e) = r { tracing::warn!(error = %e, "cannot listen for Ctrl-C") },
        () = term => {}
    }
}

/// The web build's configuration: the environment, and the home gate (with its sign-out page, if named) when its secret
/// file is named.
fn web_config() -> cutroom_core::Result<(Config, Option<Gate>)> {
    let gate = std::env::var_os(GATE_SECRET_FILE_VAR)
        .map(|file| -> cutroom_core::Result<Gate> {
            let sign_out = std::env::var(GATE_LOGOUT_URL_VAR).ok();
            Gate::from_file(std::path::Path::new(&file))?.with_logout_url(sign_out.as_deref())
        })
        .transpose()?;
    let config = Config::from_env()?;
    // The password is the way back in when the gate is down.
    if gate.is_some() && config.password.is_none() {
        return Err(cutroom_core::Error::Config(format!("{GATE_SECRET_FILE_VAR} needs CUTROOM_PASSWORD")));
    }
    Ok((config, gate))
}

async fn serve() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    // Reads the `<NAME>_FILE` secrets: a few small files, once, off the async threads.
    let (config, gate) = match tokio::task::spawn_blocking(web_config)
        .await
        .unwrap_or_else(|e| Err(cutroom_core::Error::Config(format!("reading the configuration stopped: {e}"))))
    {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "cannot start");
            return ExitCode::FAILURE;
        }
    };
    let listener = match TcpListener::bind(&config.bind).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(error = %e, bind = %config.bind, "could not listen");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(bind = %config.bind, "cutroom listening");
    match cutroom_server::serve_behind_gate(config, gate, listener, shutdown_signal()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "cutroom stopped");
            ExitCode::FAILURE
        }
    }
}

async fn services() -> ExitCode {
    match Box::pin(cutroom_server::services_report()).await {
        Ok(report) => match std::io::Write::write_all(&mut std::io::stdout(), report.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("could not write the report: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("could not check the services: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run_transcribe(args: Vec<String>) -> ExitCode {
    let parsed = match transcribe::parse_args(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return usage();
        }
    };
    match transcribe::run(parsed).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") | None => serve().await,
        Some("services") => services().await,
        Some("transcribe") => run_transcribe(args.split_off(1)).await,
        Some(flag) if flag.starts_with('-') => run_transcribe(args).await,
        Some(_) => usage(),
    }
}
