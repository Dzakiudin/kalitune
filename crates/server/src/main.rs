use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use kalitune_server::library::Library;
use kalitune_server::{app_with_port, net};

#[derive(Parser)]
#[command(
    name = "kalitune",
    version,
    about = "KaliTune: latihan kalimba di HP lewat Wi-Fi lokal"
)]
struct Cli {
    /// Port server
    #[arg(long, default_value_t = 8080)]
    port: u16,
    /// Folder perpustakaan lagu
    #[arg(long)]
    library: Option<PathBuf>,
}

fn default_library() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KaliTune")
        .join("library")
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let dir = cli.library.unwrap_or_else(default_library);
    let ffmpeg = std::env::var_os("KALITUNE_FFMPEG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let lib = match Library::open(dir.clone()) {
        Ok(l) => Arc::new(l.with_ffmpeg(ffmpeg)),
        Err(e) => {
            eprintln!("Gagal membuka perpustakaan {}: {e}", dir.display());
            return ExitCode::FAILURE;
        }
    };

    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", cli.port)).await {
        Ok(l) => l,
        Err(e) if e.kind() == ErrorKind::AddrInUse => {
            eprintln!(
                "Port {} sudah dipakai, coba --port {}",
                cli.port,
                cli.port.saturating_add(1)
            );
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("Gagal membuka port {}: {e}", cli.port);
            return ExitCode::FAILURE;
        }
    };

    let urls = net::lan_urls(cli.port);
    let main_url = urls
        .first()
        .cloned()
        .unwrap_or_else(|| format!("http://127.0.0.1:{}", cli.port));
    println!("KaliTune");
    println!("{main_url}");
    for u in urls.iter().skip(1) {
        println!("{u}");
    }
    println!("{}", net::qr_terminal(&main_url));
    println!("Perpustakaan: {}", dir.display());

    if let Err(e) = axum::serve(listener, app_with_port(lib, cli.port)).await {
        eprintln!("Server berhenti: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
