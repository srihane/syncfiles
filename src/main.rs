use std::path::PathBuf;

use clap::Parser;
use syncfiles::{App, Options, DEFAULT_SYNC_PORT, DEFAULT_UI_PORT};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "syncfiles", version, about = "Synchronise des dossiers entre vos machines, depuis une interface web locale.")]
struct Cli {
    /// Dossier de configuration (par défaut : dossier de config de l'utilisateur)
    #[arg(long)]
    home: Option<PathBuf>,
    /// Port de l'interface web (accessible uniquement depuis cette machine)
    #[arg(long, default_value_t = DEFAULT_UI_PORT)]
    ui_port: u16,
    /// Port de synchronisation entre machines
    #[arg(long, default_value_t = DEFAULT_SYNC_PORT)]
    sync_port: u16,
    /// Ne pas ouvrir le navigateur au démarrage
    #[arg(long)]
    no_browser: bool,
    /// Désactiver la découverte automatique sur le réseau local
    #[arg(long)]
    no_discovery: bool,
}

/// Une instance de SyncFiles répond-elle déjà sur ce port ?
fn already_running(ui_port: u16) -> bool {
    use std::io::{Read, Write};
    use std::time::Duration;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], ui_port));
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET /api/state HTTP/1.0\r\nHost: localhost:{ui_port}\r\n\r\n");
    let mut body = String::new();
    s.write_all(req.as_bytes()).is_ok() && s.read_to_string(&mut body).is_ok() && body.contains("\"me\"")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("syncfiles=info")))
        .init();
    let cli = Cli::parse();
    let home = cli.home.unwrap_or_else(|| {
        directories::ProjectDirs::from("", "", "SyncFiles")
            .map(|d| d.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".syncfiles"))
    });

    // Un double-clic alors que SyncFiles tourne déjà : on rouvre simplement son interface.
    if already_running(cli.ui_port) {
        let url = format!("http://localhost:{}", cli.ui_port);
        println!("\n  SyncFiles est déjà lancé → {url}\n");
        if !cli.no_browser {
            let _ = open::that_detached(&url);
        }
        return Ok(());
    }

    let app = App::start(Options {
        home,
        ui_port: cli.ui_port,
        sync_port: cli.sync_port,
        open_browser: !cli.no_browser,
        mdns: !cli.no_discovery,
        ui: true,
    })
    .await?;

    let url = format!("http://localhost:{}", app.ui_port());
    println!("\n  SyncFiles est lancé → {url}\n  Ctrl+C pour arrêter.\n");
    if app.opts.open_browser {
        let _ = open::that_detached(&url);
    }
    tokio::signal::ctrl_c().await?;
    Ok(())
}
