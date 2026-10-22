// En release sous Windows : pas de fenêtre de console, SyncFiles tourne en arrière-plan.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::{IsTerminal, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::Value;
use syncfiles::{autostart, App, Options, DEFAULT_SYNC_PORT, DEFAULT_UI_PORT};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "syncfiles", version, about = "Synchronise des dossiers entre vos machines, depuis une interface web locale.")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Dossier de configuration (par défaut : dossier de config de l'utilisateur)
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// Port de l'interface web (accessible uniquement depuis cette machine)
    #[arg(long, global = true, default_value_t = DEFAULT_UI_PORT)]
    ui_port: u16,
    /// Port de synchronisation entre machines
    #[arg(long, global = true, default_value_t = DEFAULT_SYNC_PORT)]
    sync_port: u16,
    /// Ne pas ouvrir le navigateur
    #[arg(long, global = true)]
    no_browser: bool,
    /// Désactiver la découverte automatique sur le réseau local
    #[arg(long, global = true)]
    no_discovery: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lance SyncFiles en arrière-plan et ouvre l'interface (commande par défaut)
    Start,
    /// Arrête SyncFiles
    Stop,
    /// Affiche l'état : dossiers, machines, lancement au démarrage
    Status,
    /// Ouvre l'interface dans le navigateur
    Open,
    /// Active ou désactive le lancement à l'ouverture de session
    Autostart {
        #[arg(value_enum)]
        action: Option<OnOff>,
    },
    /// Met en pause la synchronisation d'un dossier
    Pause {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Reprend la synchronisation d'un dossier
    Resume {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Liste les points de restauration d'un dossier
    Versions {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Crée maintenant un point de restauration
    Snapshot {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Rembobine un dossier vers un point de restauration (met sa synchro en pause)
    Rollback {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
        /// Numéro affiché par « syncfiles versions » (1 = le plus récent) ou identifiant
        version: String,
        /// Ne pas demander de confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Lance SyncFiles au premier plan (journaux dans le terminal, Ctrl+C pour arrêter)
    Run,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnOff {
    On,
    Off,
}

impl Cli {
    fn options(&self) -> Options {
        Options {
            home: self.home.clone().unwrap_or_else(|| {
                directories::ProjectDirs::from("", "", "SyncFiles")
                    .map(|d| d.config_dir().to_path_buf())
                    .unwrap_or_else(|| PathBuf::from(".syncfiles"))
            }),
            ui_port: self.ui_port,
            sync_port: self.sync_port,
            open_browser: !self.no_browser,
            mdns: !self.no_discovery,
            ui: true,
        }
    }

    fn url(&self) -> String {
        format!("http://localhost:{}", self.ui_port)
    }
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        None | Some(Cmd::Start) => start(&cli),
        Some(Cmd::Stop) => stop(&cli),
        Some(Cmd::Status) => status(&cli),
        Some(Cmd::Open) => open(&cli),
        Some(Cmd::Autostart { action }) => set_autostart(&cli, action),
        Some(Cmd::Pause { ref dossier }) => set_paused(&cli, dossier, true),
        Some(Cmd::Resume { ref dossier }) => set_paused(&cli, dossier, false),
        Some(Cmd::Versions { ref dossier }) => versions(&cli, dossier),
        Some(Cmd::Snapshot { ref dossier }) => snapshot(&cli, dossier),
        Some(Cmd::Rollback { ref dossier, ref version, yes }) => rollback(&cli, dossier, version, yes),
        Some(Cmd::Run) => run(&cli),
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

// --- Dialogue avec l'instance en cours ------------------------------------------

/// Requête HTTP minimale vers l'interface locale ; renvoie (code, corps).
fn request(ui_port: u16, method: &str, path: &str, body: &str, timeout: Duration) -> Option<(u16, String)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], ui_port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(timeout)).ok()?;
    let req = format!(
        "{method} {path} HTTP/1.0\r\nHost: localhost:{ui_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).ok()?;
    let resp = String::from_utf8_lossy(&resp);
    let (head, body) = resp.split_once("\r\n\r\n")?;
    let code = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((code, body.to_string()))
}

fn http(ui_port: u16, method: &str, path: &str) -> Option<String> {
    request(ui_port, method, path, "{}", Duration::from_secs(3)).map(|(_, b)| b)
}

/// Appel d'API qui doit réussir : renvoie le JSON, ou l'erreur expliquée par SyncFiles.
fn api(cli: &Cli, method: &str, path: &str, body: Value, timeout: Duration) -> Result<Value> {
    let (code, text) = request(cli.ui_port, method, path, &body.to_string(), timeout)
        .ok_or_else(|| anyhow!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start"))?;
    let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code >= 400 {
        bail!("{}", json["error"].as_str().unwrap_or("requête refusée"));
    }
    Ok(json)
}

/// L'état de l'instance en cours, ou `None` si SyncFiles n'est pas lancé.
fn running_state(ui_port: u16) -> Option<Value> {
    http(ui_port, "GET", "/api/state").and_then(|b| serde_json::from_str::<Value>(&b).ok()).filter(|v| v.get("me").is_some())
}

/// Retrouve un dossier par son nom, son identifiant ou son chemin.
fn find_folder(cli: &Cli, query: &str) -> Result<Value> {
    let state = running_state(cli.ui_port).ok_or_else(|| anyhow!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start"))?;
    let folders = state["folders"].as_array().cloned().unwrap_or_default();
    let as_path = std::fs::canonicalize(query).ok();
    let found = folders.iter().find(|f| {
        let path = f["path"].as_str().unwrap_or("");
        f["id"] == query
            || f["label"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(query))
            || path == query
            || as_path.as_ref().is_some_and(|p| std::fs::canonicalize(path).ok().as_ref() == Some(p))
    });
    match found {
        Some(f) => Ok(f.clone()),
        None => {
            let names: Vec<&str> = folders.iter().filter_map(|f| f["label"].as_str()).collect();
            if names.is_empty() {
                bail!("Aucun dossier synchronisé pour l'instant");
            }
            bail!("Dossier « {query} » introuvable. Dossiers : {}", names.join(", "))
        }
    }
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

// --- Commandes -------------------------------------------------------------------------

fn start(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_some() {
        println!("SyncFiles est déjà lancé → {}", cli.url());
        return open(cli);
    }
    let opts = cli.options();
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(autostart::run_args(&opts)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut cmd);
    cmd.spawn()?;

    if !wait_until(Duration::from_secs(15), || running_state(cli.ui_port).is_some()) {
        bail!("SyncFiles n'a pas démarré. Détails dans {}", opts.home.join("syncfiles.log").display());
    }
    println!("SyncFiles tourne en arrière-plan → {}", cli.url());
    println!("Vous pouvez fermer ce terminal. Pour l'arrêter : syncfiles stop");
    open(cli)
}

/// Détache le processus du terminal : le fermer n'arrête pas SyncFiles.
fn detach(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid est async-signal-safe et n'utilise aucune mémoire partagée.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }
}

fn stop(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_none() {
        println!("SyncFiles n'est pas lancé.");
        return Ok(());
    }
    http(cli.ui_port, "POST", "/api/quit");
    if !wait_until(Duration::from_secs(10), || running_state(cli.ui_port).is_none()) {
        bail!("SyncFiles ne s'est pas arrêté");
    }
    println!("SyncFiles est arrêté.");
    Ok(())
}

fn open(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_none() {
        bail!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start");
    }
    if !cli.no_browser {
        let _ = open::that_detached(cli.url());
    }
    Ok(())
}

fn set_autostart(cli: &Cli, action: Option<OnOff>) -> Result<()> {
    match action {
        Some(OnOff::On) => {
            autostart::set(true, &cli.options())?;
            println!("SyncFiles se lancera à chaque ouverture de session.");
        }
        Some(OnOff::Off) => {
            autostart::set(false, &cli.options())?;
            println!("SyncFiles ne se lancera plus à l'ouverture de session.");
        }
        None => println!("Lancement au démarrage : {}", if autostart::is_enabled() { "activé" } else { "désactivé" }),
    }
    Ok(())
}

fn human_bytes(n: u64) -> String {
    let units = ["o", "Ko", "Mo", "Go", "To"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} o") } else { format!("{v:.1} {}", units[i]) }
}

fn status(cli: &Cli) -> Result<()> {
    let autostart = if autostart::is_enabled() { "activé" } else { "désactivé" };
    let Some(s) = running_state(cli.ui_port) else {
        println!("○ SyncFiles est arrêté   (lancement au démarrage : {autostart})");
        println!("  Lancer : syncfiles start");
        return Ok(());
    };
    let str_of = |v: &Value| v.as_str().unwrap_or("").to_string();
    println!("● SyncFiles est en marche → {}", cli.url());
    println!("  Machine   : {} ({})", str_of(&s["me"]["name"]), str_of(&s["me"]["id"]));
    if let Some(addr) = s["me"]["address"].as_str() {
        println!("  Adresse   : {addr}");
    }
    println!("  Démarrage : {autostart}");

    let folders = s["folders"].as_array().cloned().unwrap_or_default();
    println!("\nDossiers ({})", folders.len());
    if folders.is_empty() {
        println!("  aucun — ajoutez-en depuis l'interface : syncfiles open");
    }
    for f in &folders {
        let st = &f["status"];
        let state = if f["paused"].as_bool() == Some(true) {
            "En pause".to_string()
        } else {
            match st["state"].as_str() {
                Some("syncing") => format!("Synchronisation ({} fichiers restants)", st["need_files"]),
                Some("scanning") => "Analyse…".into(),
                Some("error") => format!("Erreur : {}", str_of(&st["error"])),
                _ => "À jour".into(),
            }
        };
        let links: Vec<String> = f["links"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| format!("{}{}", str_of(&l["name"]), if l["online"].as_bool() == Some(true) { "" } else { " (hors ligne)" }))
            .collect();
        println!("  {}  —  {}", str_of(&f["label"]), str_of(&f["path"]));
        println!(
            "      {state} · {} fichiers · {}{}",
            st["files"].as_u64().unwrap_or(0),
            human_bytes(st["bytes"].as_u64().unwrap_or(0)),
            if links.is_empty() { String::new() } else { format!(" · avec {}", links.join(", ")) }
        );
    }

    let devices = s["devices"].as_array().cloned().unwrap_or_default();
    println!("\nMachines ({})", devices.len());
    for d in &devices {
        let online = d["online"].as_bool() == Some(true);
        println!("  {} {}{}", if online { "●" } else { "○" }, str_of(&d["name"]), if online { "" } else { " (hors ligne)" });
    }
    let conflicts = s["conflicts"].as_array().map_or(0, |c| c.len());
    if conflicts > 0 {
        println!("\n⚠ {conflicts} conflit(s) à résoudre dans l'interface : syncfiles open");
    }
    Ok(())
}

fn set_paused(cli: &Cli, query: &str, paused: bool) -> Result<()> {
    let f = find_folder(cli, query)?;
    let id = f["id"].as_str().unwrap_or("");
    api(cli, "POST", &format!("/api/folders/{id}"), serde_json::json!({ "paused": paused }), Duration::from_secs(5))?;
    let label = f["label"].as_str().unwrap_or("");
    if paused {
        println!("Synchro de « {label} » en pause.");
    } else {
        println!("Synchro de « {label} » reprise : les changements sont envoyés aux autres machines.");
    }
    Ok(())
}

fn format_time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "auto" => "automatique",
        "manual" => "manuel",
        "before-restore" => "avant restauration",
        _ => "",
    }
}

fn version_list(cli: &Cli, folder_id: &str) -> Result<(Vec<Value>, u64)> {
    let v = api(cli, "GET", &format!("/api/folders/{folder_id}/versions"), Value::Null, Duration::from_secs(30))?;
    Ok((v["versions"].as_array().cloned().unwrap_or_default(), v["disk_usage"].as_u64().unwrap_or(0)))
}

fn versions(cli: &Cli, query: &str) -> Result<()> {
    let f = find_folder(cli, query)?;
    let (list, usage) = version_list(cli, f["id"].as_str().unwrap_or(""))?;
    println!("Points de restauration de « {} » — {} utilisés, conservés {} jours", f["label"].as_str().unwrap_or(""), human_bytes(usage), f["snapshot_days"]);
    if list.is_empty() {
        println!("  aucun pour l'instant (un point est créé automatiquement chaque jour, ou : syncfiles snapshot {query})");
    }
    for (i, v) in list.iter().enumerate() {
        println!(
            "  {:>2}. {}   {:<19} {:>6} fichiers  {:>9}   ({})",
            i + 1,
            format_time(v["time"].as_i64().unwrap_or(0)),
            kind_label(v["kind"].as_str().unwrap_or("")),
            v["files"].as_u64().unwrap_or(0),
            human_bytes(v["bytes"].as_u64().unwrap_or(0)),
            v["id"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

fn snapshot(cli: &Cli, query: &str) -> Result<()> {
    let f = find_folder(cli, query)?;
    println!("Création du point de restauration…");
    let r = api(cli, "POST", &format!("/api/folders/{}/versions", f["id"].as_str().unwrap_or("")), Value::Null, Duration::from_secs(3600))?;
    let v = &r["version"];
    println!("Point créé : {} ({} fichiers, {})", format_time(v["time"].as_i64().unwrap_or(0)), v["files"], human_bytes(v["bytes"].as_u64().unwrap_or(0)));
    Ok(())
}

fn rollback(cli: &Cli, query: &str, version: &str, yes: bool) -> Result<()> {
    let f = find_folder(cli, query)?;
    let (fid, label) = (f["id"].as_str().unwrap_or("").to_string(), f["label"].as_str().unwrap_or("").to_string());
    let (list, _) = version_list(cli, &fid)?;
    let chosen = match version.parse::<usize>() {
        Ok(n) if n >= 1 && n <= list.len() => list[n - 1].clone(),
        _ => list.iter().find(|v| v["id"] == version).cloned().ok_or_else(|| anyhow!("Version « {version} » introuvable : voir syncfiles versions {query}"))?,
    };
    let vid = chosen["id"].as_str().unwrap_or("");
    let diff = api(cli, "GET", &format!("/api/folders/{fid}/versions/{vid}/diff"), Value::Null, Duration::from_secs(600))?;
    let list_of = |k: &str| diff[k].as_array().cloned().unwrap_or_default();
    let (restore, replace, delete) = (list_of("restore"), list_of("replace"), list_of("delete"));

    println!("Rembobiner « {label} » au {} :", format_time(chosen["time"].as_i64().unwrap_or(0)));
    for (title, items) in [("recréés", &restore), ("remplacés", &replace), ("supprimés", &delete)] {
        println!("  {:>5} fichier(s) {title}", items.len());
        for p in items.iter().take(8) {
            println!("          {}", p.as_str().unwrap_or(""));
        }
        if items.len() > 8 {
            println!("          … et {} autre(s)", items.len() - 8);
        }
    }
    if restore.is_empty() && replace.is_empty() && delete.is_empty() {
        println!("Le dossier est déjà dans cet état : rien à faire.");
        return Ok(());
    }
    println!("La synchro de ce dossier sera mise en pause et un point « avant restauration » sera créé pour pouvoir annuler.");
    if !yes {
        print!("Continuer ? [o/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "o" | "oui" | "y" | "yes") {
            println!("Annulé.");
            return Ok(());
        }
    }
    let r = api(cli, "POST", &format!("/api/folders/{fid}/versions/{vid}/restore"), Value::Null, Duration::from_secs(3600))?;
    println!("Restauré : {} fichier(s) écrit(s), {} supprimé(s).", r["written"], r["deleted"]);
    println!("La synchro de « {label} » est en pause : les autres machines n'ont pas changé.");
    println!("Vérifiez le dossier, puis envoyez cette version aux autres : syncfiles resume \"{label}\"");
    Ok(())
}

/// Dans un terminal, les journaux s'affichent ; en arrière-plan, ils vont dans `syncfiles.log`.
fn init_logging(home: &Path) {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("syncfiles=info"));
    if std::io::stdout().is_terminal() {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
        return;
    }
    let _ = std::fs::create_dir_all(home);
    let path = home.join("syncfiles.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 5 * 1024 * 1024) {
        let _ = std::fs::rename(&path, home.join("syncfiles.old.log"));
    }
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => tracing_subscriber::fmt()
            .with_env_filter(filter())
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .init(),
        Err(_) => tracing_subscriber::fmt().with_env_filter(filter()).init(),
    }
}

fn run(cli: &Cli) -> Result<()> {
    let opts = cli.options();
    init_logging(&opts.home);
    if running_state(cli.ui_port).is_some() {
        println!("SyncFiles est déjà lancé → {}", cli.url());
        return Ok(());
    }
    tokio::runtime::Runtime::new()?.block_on(async {
        let app = App::start(opts).await.inspect_err(|e| tracing::error!("démarrage impossible : {e:#}"))?;
        let url = format!("http://localhost:{}", app.ui_port());
        println!("\n  SyncFiles est lancé → {url}\n  Ctrl+C pour arrêter.\n");
        if app.opts.open_browser {
            let _ = open::that_detached(&url);
        }
        tokio::signal::ctrl_c().await?;
        Ok(())
    })
}
