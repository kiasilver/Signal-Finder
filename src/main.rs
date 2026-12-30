use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use signal_finder::api::build_router;
use signal_finder::config::resolve_data_dir;
use signal_finder::netinfo::{local_ipv4s, primary_local_ipv4};
use signal_finder::poller::run_poller;
use signal_finder::state::{AppArgs, AppState};

const DEFAULT_PORT: u16 = 8765;

struct Cli {
    port: u16,
    bind: String,
    open_browser: bool,
    config_dir: Option<PathBuf>,
    allow_remote_setup: bool,
}

fn print_help() {
    println!(
        r#"Signal Finder {version} — رادار سیگنال و جهت‌یاب مودم‌های هواوی

USAGE:
  SignalFinder.exe [OPTIONS]
  signal-finder [OPTIONS]

OPTIONS:
  -p, --port <PORT>         Web server port (default: {port})
      --bind <ADDR>         Bind address (default: 0.0.0.0, LAN + localhost)
      --no-open             Do not open the browser automatically
      --config-dir <DIR>    Store config.json / places.json in DIR
      --allow-remote-setup  Allow changing modem settings from other LAN devices
                            (off by default: setup is only allowed from this PC)
  -h, --help                Show this help
  -V, --version             Show version

ENVIRONMENT:
  SIGNAL_FINDER_CONFIG_DIR  Alternative way to set the config directory

The first launch opens a setup wizard in the browser. Connect this computer to
the modem's Wi-Fi / LAN (or plug in USB), then follow the wizard.
"#,
        version = env!("CARGO_PKG_VERSION"),
        port = DEFAULT_PORT
    );
}

fn parse_args() -> Result<Cli, String> {
    let mut cli = Cli {
        port: DEFAULT_PORT,
        bind: "0.0.0.0".to_string(),
        open_browser: true,
        config_dir: None,
        allow_remote_setup: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("signal-finder {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-p" | "--port" => {
                let raw = args.next().ok_or("--port needs a value")?;
                cli.port = raw
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or_else(|| format!("invalid port: {raw}"))?;
            }
            "--bind" => {
                cli.bind = args.next().ok_or("--bind needs a value")?;
            }
            "--no-open" => cli.open_browser = false,
            "--config-dir" => {
                let raw = args.next().ok_or("--config-dir needs a value")?;
                cli.config_dir = Some(PathBuf::from(raw));
            }
            "--allow-remote-setup" => cli.allow_remote_setup = true,
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(cli)
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("\nStopping Signal Finder…");
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {e}\n");
            print_help();
            return ExitCode::from(2);
        }
    };

    let data_dir = resolve_data_dir(cli.config_dir);
    let local_ips = local_ipv4s();
    let primary_ip = primary_local_ipv4();
    let state = Arc::new(AppState::new(AppArgs {
        data_dir: data_dir.clone(),
        bind: cli.bind.clone(),
        port: cli.port,
        open_browser: cli.open_browser,
        allow_remote_setup: cli.allow_remote_setup,
        local_ips,
        primary_ip,
    }));

    tokio::spawn(run_poller(state.clone()));

    let bind_addr = format!("{}:{}", cli.bind, cli.port);
    let listener = match tokio::net::TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!(
                "Could not listen on {bind_addr}: {e}\n\
                 Signal Finder may already be running. Open http://127.0.0.1:{} or choose another port with --port.",
                cli.port
            );
            return ExitCode::from(1);
        }
    };

    let local_url = format!("http://127.0.0.1:{}", cli.port);
    println!("Signal Finder v{}", env!("CARGO_PKG_VERSION"));
    println!("  On this PC : {local_url}");
    if let Some(ip) = state.args.primary_ip {
        let lan = if cli.port == 80 {
            format!("http://{ip}")
        } else {
            format!("http://{ip}:{}", cli.port)
        };
        println!("  Phone/tablet (same Wi-Fi): {lan}");
    } else {
        println!("  No LAN address detected — phone/tablet access is unavailable.");
    }
    println!("  Config dir : {}", data_dir.display());
    println!("  Press Ctrl+C to stop.\n");

    if cli.open_browser {
        let url = local_url.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(450)).await;
            if let Err(e) = webbrowser::open(&url) {
                eprintln!("Could not open the browser automatically ({e}). Open {url} manually.");
            }
        });
    }

    let app = build_router(state.clone());
    let serve = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal());

    match serve.await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Server error: {e}");
            ExitCode::from(1)
        }
    }
}
