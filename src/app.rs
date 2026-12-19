//! État central de l'application et orchestration : dossiers, machines, synchro.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures::stream::{self, StreamExt};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, oneshot, Notify};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tracing::{info, warn};

use crate::config::{Config, ConflictPolicy, DeviceConfig, FolderConfig, FolderLink, FolderMode};
use crate::identity::Identity;
use crate::index::{self, fs_path, mtime_ns, remove_empty_parents, tmp_path, valid_rel_path, FileInfo, Index, Vector, BLOCK_SIZE};
use crate::net::{self, Msg, INDEX_CHUNK};
use crate::snapshot;
use crate::sync::{conflict_name, decide, Action};

#[derive(Clone, Debug)]
pub struct Options {
    pub home: PathBuf,
    pub ui_port: u16,
    pub sync_port: u16,
    pub open_browser: bool,
    pub mdns: bool,
    pub ui: bool,
}

#[derive(Clone, PartialEq)]
pub struct Discovered {
    pub name: String,
    pub addrs: Vec<SocketAddr>,
    pub fullname: String,
}

pub struct Pairing {
    pub name: String,
    pub addr: SocketAddr,
    pub code: String,
    pub incoming: bool,
    pub responder: Option<oneshot::Sender<bool>>,
}

#[derive(Clone, Serialize)]
pub struct Invitation {
    pub device_id: String,
    pub device_name: String,
    pub folder_id: String,
    pub label: String,
    pub policy: ConflictPolicy,
}

#[derive(Clone, Serialize)]
pub struct Activity {
    pub time: i64,
    pub folder: String,
    pub path: String,
    pub kind: String,
    pub device: String,
}

#[derive(Clone, Serialize, Default)]
pub struct FolderStatus {
    pub state: String,
    pub need_files: u64,
    pub need_bytes: u64,
    pub done_bytes: u64,
    // Progression du parcours en cours, distincte du dernier index enregistré.
    pub scan_files: u64,
    pub scan_bytes: u64,
    pub error: Option<String>,
    pub last_sync: Option<i64>,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct PendingConflict {
    pub path: String,
    pub peer_id: String,
    pub local: FileInfo,
    pub remote: FileInfo,
}

pub struct Folder {
    pub id: String,
    /// Sérialise scans, téléchargements et résolutions de conflits sur un dossier.
    op: Arc<tokio::sync::Mutex<()>>,
    pub index: Mutex<Index>,
    /// Index annoncé par chaque machine : device_id → chemin → entrée.
    pub remote: Mutex<HashMap<String, HashMap<String, FileInfo>>>,
    pub status: Mutex<FolderStatus>,
    pub conflicts: Mutex<Vec<PendingConflict>>,
    pull_queued: Mutex<HashSet<String>>,
    scan_tx: mpsc::UnboundedSender<()>,
    _watcher: Mutex<Option<RecommendedWatcher>>,
}

pub struct Peer {
    pub id: String,
    pub name: String,
    pub addr: SocketAddr,
    /// Machine qui a ouvert la connexion (pour départager les connexions doubles).
    pub dialer: String,
    pub conn: u64,
    tx: mpsc::UnboundedSender<Msg>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Result<Vec<u8>, String>>>>,
    next_req: AtomicU64,
    pub close: Notify,
}

impl Peer {
    pub fn new(id: String, name: String, addr: SocketAddr, dialer: String, tx: mpsc::UnboundedSender<Msg>, conn: u64) -> Self {
        Self { id, name, addr, dialer, conn, tx, pending: Mutex::new(HashMap::new()), next_req: AtomicU64::new(1), close: Notify::new() }
    }

    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }

    fn send_policy(&self, folder_id: &str, link: &FolderLink) {
        self.send(Msg::PolicyUpdate {
            folder_id: folder_id.into(),
            policy: link.policy.mirrored(),
            revision: link.policy_revision,
        });
    }

    pub async fn request(&self, folder_id: &str, path: &str, offset: u64, size: u32) -> Result<Vec<u8>> {
        self.call(|id| Msg::Request { id, folder_id: folder_id.into(), path: path.into(), offset, size }, 60).await
    }

    /// Envoie une requête numérotée et attend la `Response` correspondante.
    pub async fn call(&self, build: impl FnOnce(u64) -> Msg, secs: u64) -> Result<Vec<u8>> {
        let id = self.next_req.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id, tx);
        self.send(build(id));
        match tokio::time::timeout(Duration::from_secs(secs), rx).await {
            Ok(Ok(Ok(data))) => Ok(data),
            Ok(Ok(Err(e))) => bail!(e),
            _ => {
                self.pending.lock().remove(&id);
                bail!("{} ne répond pas", self.name)
            }
        }
    }
}

pub struct App {
    pub opts: Options,
    pub identity: Identity,
    pub config: Mutex<Config>,
    pub peers: Mutex<HashMap<String, Arc<Peer>>>,
    pub discovered: Mutex<HashMap<String, Discovered>>,
    pairings: Mutex<HashMap<String, Pairing>>,
    invitations: Mutex<Vec<Invitation>>,
    folders: Mutex<HashMap<String, Arc<Folder>>>,
    activity: Mutex<VecDeque<Activity>>,
    dialing: Mutex<HashSet<String>>,
    /// Machines associées qui ne nous reconnaissent plus : il faut redemander l'association.
    forgotten: Mutex<HashSet<String>>,
    /// Prise de main reçue : machine → accordée (false : demande en attente de réponse).
    control_in: Mutex<HashMap<String, bool>>,
    /// Prise de main demandée : machine → accordée (false : en attente de l'autre machine).
    control_out: Mutex<HashMap<String, bool>>,
    /// Codes d'accès à usage unique (chiffres seuls → expiration) et erreurs de saisie depuis le dernier code.
    control_codes: Mutex<(HashMap<String, i64>, u32)>,
    pub dial_now: Notify,
    /// Relance tout de suite la recherche des machines du réseau local.
    pub rediscover: Notify,
    pub mdns: Mutex<Option<mdns_sd::ServiceDaemon>>,
    pub events: broadcast::Sender<()>,
    pub(crate) updates: crate::update::Updates,
    pub acceptor: TlsAcceptor,
    pub connector: TlsConnector,
    sync_port: AtomicU16,
    ui_port: AtomicU16,
    conn_seq: AtomicU64,
}

/// Durée de validité d'un code de prise de main.
const CONTROL_CODE_SECS: i64 = 600;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Un identifiant de machine (ou son début, au moins 8 caractères) normalisé sans tirets ni espaces,
/// ou `None` si `s` ressemble plutôt à une adresse (IP, port, nom d'hôte avec un point).
fn as_device_id(s: &str) -> Option<String> {
    let id: String = s.chars().filter(|c| !matches!(c, '-' | ' ')).collect::<String>().to_ascii_uppercase();
    let base32 = id.chars().all(|c| c.is_ascii_uppercase() || ('2'..='7').contains(&c));
    (id.len() >= 8 && base32 && id.chars().any(|c| c.is_ascii_alphabetic())).then_some(id)
}

fn expand_home(p: &str) -> PathBuf {
    let p = p.trim();
    if let Some(rest) = p.strip_prefix("~") {
        if let Some(home) = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()) {
            return home.join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(p)
}

/// Nom lisible de l'ordinateur (« MacBook Pro de Samy » plutôt que « macbook-pro-de-samy »).
fn default_machine_name() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output() {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !name.is_empty() {
            return name;
        }
    }
    gethostname::gethostname().to_string_lossy().split('.').next().unwrap_or("Machine").to_string()
}

fn random_id() -> String {
    use rand::Rng;
    const CHARS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let s: String = (0..10).map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char).collect();
    format!("{}-{}", &s[..5], &s[5..])
}

/// Le fichier sur disque correspond-il encore à ce que l'index connaît ?
/// Sinon un changement local n'a pas encore été scanné et on ne doit pas l'écraser.
fn disk_matches(path: &Path, local: Option<&FileInfo>) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(m) => match local {
            Some(l) if !l.deleted => m.is_file() && m.len() == l.size && mtime_ns(&m) == l.mtime,
            _ => false,
        },
        Err(_) => local.map_or(true, |l| l.deleted),
    }
}


impl App {
    pub async fn start(opts: Options) -> Result<Arc<App>> {
        std::fs::create_dir_all(opts.home.join("index"))
            .with_context(|| format!("impossible de créer {}", opts.home.display()))?;
        let identity = Identity::load_or_create(&opts.home)?;
        let mut config = Config::load(&opts.home)?;
        if config.name.is_empty() {
            config.name = default_machine_name();
            config.save(&opts.home)?;
        }

        let listener = TcpListener::bind(("0.0.0.0", opts.sync_port))
            .await
            .with_context(|| format!("port de synchro {} indisponible", opts.sync_port))?;
        let sync_port = listener.local_addr()?.port();

        let (acceptor, connector) = net::tls_configs(&identity)?;
        let (events, _) = broadcast::channel(1024);
        let app = App {
            opts: opts.clone(),
            identity,
            config: Mutex::new(config),
            peers: Default::default(),
            discovered: Default::default(),
            pairings: Default::default(),
            invitations: Default::default(),
            control_in: Default::default(),
            control_out: Default::default(),
            control_codes: Default::default(),
            folders: Default::default(),
            activity: Default::default(),
            dialing: Default::default(),
            forgotten: Default::default(),
            dial_now: Notify::new(),
            rediscover: Notify::new(),
            mdns: Mutex::new(None),
            events,
            updates: Default::default(),
            acceptor,
            connector,
            sync_port: AtomicU16::new(sync_port),
            ui_port: AtomicU16::new(0),
            conn_seq: AtomicU64::new(1),
        };
        let app = Arc::new(app);
        info!("machine {} — {}", app.name(), app.identity.id);

        let folders = app.config.lock().folders.clone();
        for f in &folders {
            app.start_folder(f);
        }

        tokio::spawn(net::accept_loop(app.clone(), listener));
        tokio::spawn(app.clone().dial_loop());
        tokio::spawn(app.clone().periodic_rescan());
        tokio::spawn(app.clone().periodic_snapshots());
        if opts.mdns {
            if let Err(e) = crate::discovery::start(app.clone()) {
                warn!("découverte réseau indisponible : {e}");
            }
        }
        if opts.ui {
            let listener = TcpListener::bind(("127.0.0.1", opts.ui_port))
                .await
                .with_context(|| format!("port de l'interface {} indisponible", opts.ui_port))?;
            app.ui_port.store(listener.local_addr()?.port(), Ordering::Relaxed);
            tokio::spawn(crate::web::serve(app.clone(), listener));
            tokio::spawn(crate::update::periodic_check(app.clone()));
        }
        Ok(app)
    }

    pub fn name(&self) -> String {
        self.config.lock().name.clone()
    }

    pub fn sync_port(&self) -> u16 {
        self.sync_port.load(Ordering::Relaxed)
    }

    pub fn ui_port(&self) -> u16 {
        self.ui_port.load(Ordering::Relaxed)
    }

    pub fn next_conn(&self) -> u64 {
        self.conn_seq.fetch_add(1, Ordering::Relaxed)
    }

    pub fn emit(&self) {
        let _ = self.events.send(());
    }

    fn save_config(&self) {
        if let Err(e) = self.config.lock().save(&self.opts.home) {
            warn!("sauvegarde de la configuration : {e}");
        }
    }

    fn folder_cfg(&self, id: &str) -> Option<FolderConfig> {
        self.config.lock().folder(id).cloned()
    }

    fn folder(&self, id: &str) -> Option<Arc<Folder>> {
        self.folders.lock().get(id).cloned()
    }

    fn peer(&self, id: &str) -> Option<Arc<Peer>> {
        self.peers.lock().get(id).cloned()
    }

    fn device_name(&self, id: &str) -> String {
        self.config.lock().device(id).map(|d| d.name.clone()).unwrap_or_else(|| id[..9.min(id.len())].to_string())
    }

    fn index_path(&self, folder_id: &str) -> PathBuf {
        self.opts.home.join("index").join(format!("{folder_id}.bin"))
    }

    fn checkpoint_path(&self, id: &str) -> PathBuf {
        self.index_path(id).with_extension("scan-v1")
    }

    fn clear_checkpoint(&self, id: &str) {
        if let Err(e) = std::fs::remove_file(self.checkpoint_path(id)) {
            if e.kind() != std::io::ErrorKind::NotFound {
                warn!("nettoyage du journal d'analyse : {e}");
            }
        }
    }

    pub fn log_activity(&self, folder: &str, path: &str, kind: &str, device: &str) {
        let mut a = self.activity.lock();
        a.push_front(Activity { time: now(), folder: folder.into(), path: path.into(), kind: kind.into(), device: device.into() });
        a.truncate(100);
        drop(a);
        self.emit();
    }

    // --- Machines ------------------------------------------------------------

    pub fn is_trusted(&self, id: &str) -> bool {
        self.config.lock().device(id).is_some()
    }

    pub fn add_pairing(&self, id: &str, p: Pairing) {
        self.pairings.lock().insert(id.to_string(), p);
        self.emit();
    }

    pub fn remove_pairing(&self, id: &str) {
        self.pairings.lock().remove(id);
        self.emit();
    }

    pub fn respond_pairing(&self, id: &str, accept: bool) -> Result<()> {
        let tx = self
            .pairings
            .lock()
            .get_mut(id)
            .and_then(|p| p.responder.take())
            .ok_or_else(|| anyhow!("demande introuvable ou expirée"))?;
        let _ = tx.send(accept);
        Ok(())
    }

    pub fn add_device(&self, id: &str, name: &str, addr: SocketAddr) {
        {
            let mut c = self.config.lock();
            if c.device(id).is_none() {
                c.devices.push(DeviceConfig { id: id.into(), name: name.into(), addresses: vec![addr.to_string()] });
            }
        }
        self.save_config();
        self.forgotten.lock().remove(id);
        self.log_activity("", "", "Machine associée", name);
    }

    pub fn update_device_seen(&self, id: &str, name: &str, addr: SocketAddr) {
        {
            let mut c = self.config.lock();
            let Some(d) = c.devices.iter_mut().find(|d| d.id == id) else { return };
            d.name = name.to_string();
            let a = addr.to_string();
            d.addresses.retain(|x| x != &a);
            d.addresses.insert(0, a);
            d.addresses.truncate(3);
        }
        self.save_config();
    }

    pub fn remove_device(&self, id: &str) {
        {
            let mut c = self.config.lock();
            c.devices.retain(|d| d.id != id);
            for f in &mut c.folders {
                f.links.retain(|l| l.device_id != id);
            }
        }
        self.save_config();
        self.invitations.lock().retain(|i| i.device_id != id);
        self.forgotten.lock().remove(id);
        self.control_in.lock().remove(id);
        self.control_out.lock().remove(id);
        for f in self.folders.lock().values() {
            f.remote.lock().remove(id);
            f.conflicts.lock().retain(|c| c.peer_id != id);
        }
        if let Some(p) = self.peers.lock().remove(id) {
            p.close.notify_one();
        }
        self.emit();
    }

    /// Arrête le processus juste après avoir répondu à la requête en cours.
    pub fn quit(&self) {
        self.quit_after_operations(Vec::new());
    }

    pub(crate) fn lock_for_update(&self) -> Result<Vec<tokio::sync::OwnedMutexGuard<()>>> {
        self.folders.lock().values().map(|f| {
            f.op.clone().try_lock_owned().map_err(|_| anyhow!("Une opération est en cours. Réessayez lorsque les dossiers seront à jour."))
        }).collect()
    }

    pub(crate) fn quit_after_operations(&self, guards: Vec<tokio::sync::OwnedMutexGuard<()>>) {
        info!("arrêt demandé");
        for p in self.peers.lock().values() {
            p.close.notify_one();
        }
        tokio::spawn(async move {
            let _guards = guards;
            tokio::time::sleep(Duration::from_millis(300)).await;
            std::process::exit(0);
        });
    }

    /// Active ou coupe les versions automatiques, et règle leur fréquence (en minutes).
    /// `max_versions` : nombre de points automatiques gardés par dossier.
    pub fn set_versions(&self, enabled: bool, every_minutes: Option<u32>, max_versions: Option<u32>) -> Result<()> {
        use crate::config::{MAX_VERSIONS_LIMIT, VERSION_INTERVAL_MAX, VERSION_INTERVAL_MIN};
        if every_minutes.is_some_and(|m| !(VERSION_INTERVAL_MIN..=VERSION_INTERVAL_MAX).contains(&m)) {
            bail!("Fréquence entre 5 minutes et 168 heures (7 jours)");
        }
        if max_versions.is_some_and(|n| !(1..=MAX_VERSIONS_LIMIT).contains(&n)) {
            bail!("Nombre de versions entre 1 et {MAX_VERSIONS_LIMIT}");
        }
        {
            let mut c = self.config.lock();
            if let Some(m) = every_minutes {
                c.versions.every_minutes = m;
            }
            if let Some(n) = max_versions {
                c.versions.max_versions = n;
            }
            c.versions.enabled = enabled;
        }
        self.save_config();
        self.emit();
        Ok(())
    }

    pub fn set_autostart(&self, enabled: bool) -> Result<()> {
        crate::autostart::set(enabled, &self.opts)?;
        self.emit();
        Ok(())
    }

    pub fn set_name(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Le nom ne peut pas être vide");
        }
        self.config.lock().name = name.to_string();
        self.save_config();
        if let Some(mdns) = self.mdns.lock().as_ref() {
            let _ = crate::discovery::announce(self, mdns);
        }
        self.emit();
        Ok(())
    }

    /// Lance l'association avec la machine à cette adresse (IP, IP:port ou nom d'hôte)
    /// ou portant cet identifiant (celui affiché en haut de l'interface de l'autre machine).
    pub async fn pair_with(self: &Arc<Self>, addr: &str) -> Result<()> {
        let addr = addr.trim();
        let by_id = match as_device_id(addr) {
            Some(wanted) => Some(self.find_by_id(&wanted).await?),
            None => None,
        };
        if let Some(Some(id)) = by_id {
            return self.pair_with_device(&id).await;
        }
        let with_port = if addr.parse::<SocketAddr>().is_ok() || addr.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) {
            addr.to_string()
        } else {
            format!("{addr}:{}", crate::DEFAULT_SYNC_PORT)
        };
        let target = tokio::net::lookup_host(&with_port)
            .await
            .ok()
            .and_then(|mut it| it.next())
            .ok_or_else(|| match by_id {
                // Ni une machine du réseau, ni un nom d'hôte : c'était sans doute un identifiant.
                Some(_) => anyhow!(
                    "Aucune machine « {addr} » sur le réseau local. Vérifiez que SyncFiles est lancé sur l'autre machine et qu'elle est sur le même Wi-Fi, \
                     ou saisissez son adresse IP (affichée dans « Associer manuellement » sur l'autre machine)."
                ),
                None => anyhow!("Adresse invalide : {addr}"),
            })?;
        self.pair_with_addr(target).await
    }

    /// Retrouve sur le réseau local la machine dont l'identifiant commence par `wanted`
    /// (sans tirets), en relançant la recherche si elle n'est pas encore connue.
    async fn find_by_id(&self, wanted: &str) -> Result<Option<String>> {
        if as_device_id(&self.identity.id).is_some_and(|me| me.starts_with(wanted)) {
            bail!("C'est l'identifiant de cette machine : saisissez celui de l'autre machine");
        }
        let find = || {
            let found: Vec<String> =
                self.discovered.lock().keys().filter(|id| as_device_id(id).is_some_and(|x| x.starts_with(wanted))).cloned().collect();
            found
        };
        let mut found = find();
        if found.is_empty() {
            self.rediscover.notify_one();
            for _ in 0..16 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                found = find();
                if !found.is_empty() {
                    break;
                }
            }
        }
        match found.len() {
            0 | 1 => Ok(found.pop()),
            _ => bail!("Plusieurs machines correspondent : saisissez l'identifiant complet"),
        }
    }

    pub async fn pair_with_device(self: &Arc<Self>, id: &str) -> Result<()> {
        let addrs = self.device_addrs(id);
        let mut last = anyhow!("Machine introuvable sur le réseau");
        for a in addrs {
            match self.pair_with_addr(a).await {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    async fn pair_with_addr(self: &Arc<Self>, addr: SocketAddr) -> Result<()> {
        let (tls, id) = net::connect(self, addr).await?;
        if self.peers.lock().contains_key(&id) {
            bail!("Cette machine est déjà associée");
        }
        let app = self.clone();
        tokio::spawn(async move {
            let _ = net::handle_conn(app, tls, id, addr, true, true).await;
        });
        Ok(())
    }

    // --- Connexions ----------------------------------------------------------

    pub fn register_peer(&self, peer: Arc<Peer>) -> bool {
        let mut peers = self.peers.lock();
        if let Some(old) = peers.get(&peer.id) {
            // Deux connexions simultanées : les deux machines gardent celle ouverte
            // par l'identifiant le plus petit. Une reconnexion dans le même sens remplace l'ancienne.
            let preferred = self.identity.id.as_str().min(peer.id.as_str());
            if old.dialer != peer.dialer && peer.dialer != preferred {
                return false;
            }
            old.close.notify_one();
        }
        peers.insert(peer.id.clone(), peer);
        drop(peers);
        self.emit();
        true
    }

    pub fn unregister_peer(&self, peer: &Peer) {
        let mut peers = self.peers.lock();
        if peers.get(&peer.id).is_some_and(|p| p.conn == peer.conn) {
            peers.remove(&peer.id);
        }
        let gone = !peers.contains_key(&peer.id);
        drop(peers);
        // La prise de main ne survit pas à la connexion : il faudra la redemander.
        if gone {
            self.control_in.lock().remove(&peer.id);
            self.control_out.lock().remove(&peer.id);
        }
        for (_, tx) in peer.pending.lock().drain() {
            let _ = tx.send(Err("connexion perdue".into()));
        }
        self.emit();
    }

    async fn dial_loop(self: Arc<Self>) {
        loop {
            self.dial_all();
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                _ = self.dial_now.notified() => {}
            }
        }
    }

    fn dial_all(self: &Arc<Self>) {
        let devices = self.config.lock().devices.clone();
        for d in devices {
            if self.peers.lock().contains_key(&d.id) || self.dialing.lock().contains(&d.id) || self.forgotten.lock().contains(&d.id) {
                continue;
            }
            let addrs = self.device_addrs(&d.id);
            if addrs.is_empty() {
                continue;
            }
            self.dialing.lock().insert(d.id.clone());
            let app = self.clone();
            tokio::spawn(async move {
                for a in addrs {
                    if let Ok((tls, id)) = net::connect(&app, a).await {
                        if id == d.id {
                            app.dialing.lock().remove(&d.id);
                            let _ = net::handle_conn(app.clone(), tls, id, a, true, false).await;
                            return;
                        }
                    }
                }
                app.dialing.lock().remove(&d.id);
            });
        }
    }

    /// Adresses connues d'une machine : celles annoncées sur le réseau, puis celles mémorisées.
    fn device_addrs(&self, id: &str) -> Vec<SocketAddr> {
        let mut addrs: Vec<SocketAddr> = self.discovered.lock().get(id).map(|x| x.addrs.clone()).unwrap_or_default();
        let saved = self.config.lock().device(id).map(|d| d.addresses.clone()).unwrap_or_default();
        for a in saved {
            if let Ok(a) = a.parse() {
                if !addrs.contains(&a) {
                    addrs.push(a);
                }
            }
        }
        addrs
    }

    pub fn on_connected(&self, peer: &Peer) {
        let folders = self.config.lock().folders.clone();
        for f in folders {
            let Some(link) = f.link(&peer.id) else { continue };
            if link.accepted {
                // Ne pas appliquer une nouvelle règle à l'index de la connexion précédente.
                if let Some(folder) = self.folder(&f.id) {
                    folder.remote.lock().remove(&peer.id);
                }
                if link.policy_revision != 0 {
                    peer.send_policy(&f.id, link);
                }
                self.send_index(peer, &f.id);
            } else {
                peer.send(Msg::ShareOffer { folder_id: f.id.clone(), label: f.label.clone(), policy: link.policy.mirrored() });
            }
        }
    }

    fn send_index(&self, peer: &Peer, folder_id: &str) {
        let Some(f) = self.folder(folder_id) else { return };
        let receive_only = self.folder_cfg(folder_id).is_some_and(|c| c.mode == FolderMode::ReceiveOnly);
        let files: Vec<FileInfo> = if receive_only { vec![] } else { f.index.lock().files.values().cloned().collect() };
        if files.is_empty() {
            peer.send(Msg::Index { folder_id: folder_id.into(), files: vec![], reset: true });
        }
        for (i, chunk) in files.chunks(INDEX_CHUNK).enumerate() {
            peer.send(Msg::Index { folder_id: folder_id.into(), files: chunk.to_vec(), reset: i == 0 });
        }
    }

    /// Diffuse des entrées modifiées à toutes les machines liées et connectées.
    fn broadcast(&self, folder_id: &str, entries: &[FileInfo]) {
        let Some(cfg) = self.folder_cfg(folder_id) else { return };
        if entries.is_empty() || cfg.mode == FolderMode::ReceiveOnly {
            return;
        }
        for link in cfg.links.iter().filter(|l| l.accepted) {
            if let Some(p) = self.peer(&link.device_id) {
                for chunk in entries.chunks(INDEX_CHUNK) {
                    p.send(Msg::Index { folder_id: folder_id.into(), files: chunk.to_vec(), reset: false });
                }
            }
        }
    }

    fn set_link_accepted(&self, folder_id: &str, device_id: &str) -> bool {
        let mut changed = false;
        {
            let mut c = self.config.lock();
            if let Some(l) = c.folder_mut(folder_id).and_then(|f| f.links.iter_mut().find(|l| l.device_id == device_id)) {
                changed = !l.accepted;
                l.accepted = true;
            }
        }
        if changed {
            self.save_config();
        }
        changed
    }

    fn drop_link(&self, folder_id: &str, device_id: &str) {
        if let Some(f) = self.config.lock().folder_mut(folder_id) {
            f.links.retain(|l| l.device_id != device_id);
        }
        self.save_config();
        if let Some(f) = self.folder(folder_id) {
            f.remote.lock().remove(device_id);
            f.conflicts.lock().retain(|c| c.peer_id != device_id);
        }
    }

    pub fn handle_msg(self: &Arc<Self>, peer: &Arc<Peer>, m: Msg) {
        match m {
            Msg::Hello { .. } | Msg::PairAccepted | Msg::Ping => {}
            // L'autre machine nous a oubliés mais nous la connaissons encore : on confirme.
            Msg::PairRequest => {
                self.forgotten.lock().remove(&peer.id);
                peer.send(Msg::PairAccepted);
                self.emit();
            }
            Msg::PairRejected => {
                if self.forgotten.lock().insert(peer.id.clone()) {
                    warn!("{} ne reconnaît plus cette machine", peer.name);
                    self.log_activity("", "", "Association perdue", &peer.name);
                }
                peer.close.notify_one();
            }
            Msg::ShareOffer { folder_id, label, policy } => {
                let linked = self.folder_cfg(&folder_id).is_some_and(|f| f.link(&peer.id).is_some());
                if linked {
                    self.set_link_accepted(&folder_id, &peer.id);
                    peer.send(Msg::ShareAccepted { folder_id: folder_id.clone() });
                    self.send_index(peer, &folder_id);
                } else {
                    let mut inv = self.invitations.lock();
                    if let Some(i) = inv.iter_mut().find(|i| i.device_id == peer.id && i.folder_id == folder_id) {
                        i.policy = policy;
                    } else {
                        inv.push(Invitation { device_id: peer.id.clone(), device_name: peer.name.clone(), folder_id, label, policy });
                    }
                }
                self.emit();
            }
            Msg::ShareAccepted { folder_id } => {
                if self.folder_cfg(&folder_id).is_some_and(|f| f.link(&peer.id).is_some()) {
                    if self.set_link_accepted(&folder_id, &peer.id) {
                        let label = self.folder_cfg(&folder_id).map(|f| f.label).unwrap_or_default();
                        self.log_activity(&label, "", "Partage accepté", &peer.name);
                    }
                    self.send_index(peer, &folder_id);
                }
            }
            Msg::ShareDeclined { folder_id } => {
                if let Some(cfg) = self.folder_cfg(&folder_id) {
                    self.drop_link(&folder_id, &peer.id);
                    self.log_activity(&cfg.label, "", "Partage refusé", &peer.name);
                }
            }
            Msg::Unshare { folder_id } => {
                self.invitations.lock().retain(|i| !(i.device_id == peer.id && i.folder_id == folder_id));
                if let Some(cfg) = self.folder_cfg(&folder_id) {
                    if cfg.link(&peer.id).is_some() {
                        self.drop_link(&folder_id, &peer.id);
                        self.log_activity(&cfg.label, "", "Partage arrêté", &peer.name);
                    }
                }
                self.emit();
            }
            Msg::PolicyUpdate { folder_id, policy, revision } => {
                let mut config = self.config.lock();
                let Some(link) = config.folder_mut(&folder_id).and_then(|f| f.links.iter_mut().find(|l| l.device_id == peer.id)) else {
                    return;
                };
                // À révision égale, les deux machines choisissent le même côté.
                // Une mise à jour sans révision vient d'une ancienne version, en direct.
                if revision != 0 && (revision < link.policy_revision
                    || (revision == link.policy_revision && (policy == link.policy || peer.id < self.identity.id))) {
                    return;
                }
                let changed = link.policy != policy;
                link.policy = policy;
                link.policy_revision = revision;
                drop(config);
                self.save_config();
                if changed {
                    self.schedule_pull(&folder_id, &peer.id);
                    self.emit();
                }
            }
            Msg::Index { folder_id, files, reset } => {
                if !self.folder_cfg(&folder_id).is_some_and(|f| f.link(&peer.id).is_some()) {
                    return;
                }
                self.set_link_accepted(&folder_id, &peer.id);
                let Some(f) = self.folder(&folder_id) else { return };
                {
                    let mut remote = f.remote.lock();
                    let map = remote.entry(peer.id.clone()).or_default();
                    if reset {
                        map.clear();
                    }
                    for fi in files.into_iter().filter(|fi| valid_rel_path(&fi.path)) {
                        map.insert(fi.path.clone(), fi);
                    }
                }
                self.schedule_pull(&folder_id, &peer.id);
            }
            Msg::Request { id, folder_id, path, offset, size } => {
                let app = self.clone();
                let peer = peer.clone();
                tokio::spawn(async move {
                    let (data, error) = match app.read_block(&peer.id, &folder_id, &path, offset, size).await {
                        Ok(d) => (d, None),
                        Err(e) => (vec![], Some(e.to_string())),
                    };
                    peer.send(Msg::Response { id, data, error });
                });
            }
            Msg::Response { id, data, error } => {
                if let Some(tx) = peer.pending.lock().remove(&id) {
                    let _ = tx.send(match error {
                        Some(e) => Err(e),
                        None => Ok(data),
                    });
                }
            }
            Msg::ControlRequest { code: Some(code) } => {
                let granted = self.use_control_code(&code);
                if granted {
                    self.control_in.lock().insert(peer.id.clone(), true);
                    self.log_activity("", "", "Prise de main accordée par code", &peer.name);
                } else {
                    warn!("{} : code de prise de main incorrect ou expiré", peer.name);
                    self.log_activity("", "", "Code de prise de main refusé", &peer.name);
                }
                peer.send(Msg::ControlReply { granted });
            }
            Msg::ControlRequest { code: None } => {
                let mut c = self.control_in.lock();
                if c.get(&peer.id) == Some(&true) {
                    drop(c);
                    peer.send(Msg::ControlReply { granted: true });
                } else {
                    c.insert(peer.id.clone(), false);
                    drop(c);
                    info!("{} demande à prendre la main", peer.name);
                    self.emit();
                }
            }
            Msg::ControlReply { granted } => {
                let mut c = self.control_out.lock();
                if !c.contains_key(&peer.id) {
                    return;
                }
                if granted {
                    c.insert(peer.id.clone(), true);
                } else {
                    c.remove(&peer.id);
                }
                drop(c);
                self.log_activity("", "", if granted { "Prise de main acceptée" } else { "Prise de main refusée" }, &peer.name);
            }
            Msg::ControlEnd => {
                let had_in = self.control_in.lock().remove(&peer.id) == Some(true);
                let had_out = self.control_out.lock().remove(&peer.id) == Some(true);
                if had_in || had_out {
                    self.log_activity("", "", "Prise de main terminée", &peer.name);
                } else {
                    self.emit();
                }
            }
            Msg::Browse { id, path } => {
                let app = self.clone();
                let peer = peer.clone();
                tokio::spawn(async move {
                    let res = async {
                        app.check_controlled_by(&peer.id)?;
                        let v = crate::web::browse_dir(Some(path)).await?;
                        Ok::<_, anyhow::Error>(serde_json::to_vec(&v)?)
                    }
                    .await;
                    let (data, error) = match res {
                        Ok(d) => (d, None),
                        Err(e) => (vec![], Some(e.to_string())),
                    };
                    peer.send(Msg::Response { id, data, error });
                });
            }
            Msg::RemotePause { id, folder_id, paused } => {
                let app = self.clone();
                let peer = peer.clone();
                tokio::spawn(async move {
                    let res = (|| {
                        app.check_controlled_by(&peer.id)?;
                        let cfg = app.folder_cfg(&folder_id).filter(|f| f.link(&peer.id).is_some());
                        let cfg = cfg.ok_or_else(|| anyhow!("Ce dossier n'est pas partagé avec votre machine"))?;
                        app.update_folder(&folder_id, None, Some(paused), None)?;
                        app.log_activity(&cfg.label, "", if paused { "Mis en pause à distance" } else { "Repris à distance" }, &peer.name);
                        Ok::<_, anyhow::Error>(())
                    })();
                    peer.send(Msg::Response { id, data: vec![], error: res.err().map(|e| e.to_string()) });
                });
            }
            Msg::RemoteAccept { id, folder_id, path } => {
                let app = self.clone();
                let peer = peer.clone();
                tokio::spawn(async move {
                    let res = async {
                        app.check_controlled_by(&peer.id)?;
                        app.accept_invitation(&peer.id, &folder_id, &path, None).await?;
                        let label = app.folder_cfg(&folder_id).map(|f| f.label).unwrap_or_default();
                        app.log_activity(&label, "", "Emplacement choisi à distance", &peer.name);
                        Ok::<_, anyhow::Error>(())
                    }
                    .await;
                    peer.send(Msg::Response { id, data: vec![], error: res.err().map(|e| e.to_string()) });
                });
            }
        }
    }

    // --- Prise de main -------------------------------------------------------

    fn check_controlled_by(&self, peer_id: &str) -> Result<()> {
        if self.control_in.lock().get(peer_id) != Some(&true) {
            bail!("Prise de main non autorisée : demandez-la d'abord à cette machine");
        }
        Ok(())
    }

    fn online_peer(&self, id: &str) -> Result<Arc<Peer>> {
        self.peer(id).ok_or_else(|| anyhow!("{} est hors ligne", self.device_name(id)))
    }

    /// Crée un code d'accès à usage unique, valable 10 minutes : la machine qui le saisit obtient la main
    /// sans confirmation. Pratique sur un serveur sans personne devant.
    pub fn new_control_code(&self) -> (String, i64) {
        use rand::Rng;
        let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32));
        let expires = now() + CONTROL_CODE_SECS;
        let mut c = self.control_codes.lock();
        c.0.retain(|_, exp| *exp > now());
        c.0.insert(code.clone(), expires);
        c.1 = 0;
        drop(c);
        info!("code de prise de main créé (valable {} min)", CONTROL_CODE_SECS / 60);
        (format!("{}-{}", &code[..3], &code[3..]), expires)
    }

    /// Consomme un code d'accès. Après 5 erreurs, tous les codes en cours sont annulés.
    fn use_control_code(&self, code: &str) -> bool {
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let mut c = self.control_codes.lock();
        c.0.retain(|_, exp| *exp > now());
        if c.0.remove(&digits).is_some() {
            return true;
        }
        c.1 += 1;
        if c.1 >= 5 {
            c.0.clear();
        }
        false
    }

    /// Demande à prendre la main sur une machine associée et en ligne, avec un code d'accès éventuel.
    pub fn request_control(&self, id: &str, code: Option<String>) -> Result<()> {
        let p = self.online_peer(id)?;
        self.control_out.lock().insert(id.to_string(), false);
        let code = code.filter(|c| !c.trim().is_empty());
        p.send(Msg::ControlRequest { code });
        self.emit();
        Ok(())
    }

    /// Accepte ou refuse la demande de prise de main d'une machine.
    pub fn respond_control(&self, id: &str, accept: bool) -> Result<()> {
        {
            let mut c = self.control_in.lock();
            if c.get(id) != Some(&false) {
                bail!("Demande introuvable ou expirée");
            }
            if accept {
                c.insert(id.to_string(), true);
            } else {
                c.remove(id);
            }
        }
        if let Some(p) = self.peer(id) {
            p.send(Msg::ControlReply { granted: accept });
        }
        let name = self.device_name(id);
        if accept {
            self.log_activity("", "", "Prise de main accordée", &name);
        } else {
            self.emit();
        }
        Ok(())
    }

    /// Met fin à la prise de main dans les deux sens (ou annule une demande en attente).
    pub fn end_control(&self, id: &str) {
        let had = self.control_in.lock().remove(id).is_some() | self.control_out.lock().remove(id).is_some();
        if let Some(p) = self.peer(id) {
            p.send(Msg::ControlEnd);
        }
        if had {
            self.log_activity("", "", "Prise de main terminée", &self.device_name(id));
        }
    }

    fn controlled_peer(&self, id: &str) -> Result<Arc<Peer>> {
        if self.control_out.lock().get(id) != Some(&true) {
            bail!("Prenez d'abord la main sur {}", self.device_name(id));
        }
        self.online_peer(id)
    }

    /// Parcourt les dossiers d'une machine sur laquelle on a la main.
    pub async fn remote_browse(&self, id: &str, path: &str) -> Result<Value> {
        let p = self.controlled_peer(id)?;
        let data = p.call(|rid| Msg::Browse { id: rid, path: path.into() }, 30).await?;
        Ok(serde_json::from_slice(&data)?)
    }

    /// Adresse IP connue d'une machine associée : celle de la connexion en cours, sinon la dernière mémorisée.
    pub fn device_ip(&self, id: &str) -> Option<std::net::IpAddr> {
        if let Some(p) = self.peer(id) {
            return Some(p.addr.ip());
        }
        self.device_addrs(id).first().map(|a| a.ip())
    }

    /// Ouvre l'outil de bureau à distance choisi vers une machine associée.
    pub fn open_remote_desktop(&self, id: &str, method: crate::remote_desktop::Method, rustdesk_id: Option<&str>) -> Result<String> {
        if !self.is_trusted(id) {
            bail!("Machine inconnue");
        }
        let ip = self.device_ip(id).ok_or_else(|| anyhow!("Adresse de {} inconnue : elle doit avoir été en ligne au moins une fois", self.device_name(id)))?;
        crate::remote_desktop::launch(method, ip, &self.device_name(id), rustdesk_id, &self.opts.home.join("remote-desktop"))
    }

    /// Met en pause ou relance un dossier partagé sur une machine dont on a la main.
    pub async fn remote_set_paused(&self, id: &str, folder_id: &str, paused: bool) -> Result<()> {
        let p = self.controlled_peer(id)?;
        p.call(|rid| Msg::RemotePause { id: rid, folder_id: folder_id.into(), paused }, 30).await?;
        let label = self.folder_cfg(folder_id).map(|f| f.label).unwrap_or_default();
        self.log_activity(&label, "", if paused { "Mis en pause sur l'autre machine" } else { "Repris sur l'autre machine" }, &p.name);
        Ok(())
    }

    /// Choisit, sur une machine dont on a la main, où elle enregistre un dossier qu'on lui partage.
    pub async fn remote_accept(&self, id: &str, folder_id: &str, path: &str) -> Result<()> {
        let p = self.controlled_peer(id)?;
        p.call(|rid| Msg::RemoteAccept { id: rid, folder_id: folder_id.into(), path: path.into() }, 60).await?;
        Ok(())
    }

    async fn read_block(&self, peer_id: &str, folder_id: &str, path: &str, offset: u64, size: u32) -> Result<Vec<u8>> {
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("dossier inconnu"))?;
        if cfg.link(peer_id).is_none() || !valid_rel_path(path) || size as usize > BLOCK_SIZE {
            bail!("requête refusée");
        }
        let mut f = tokio::fs::File::open(fs_path(&cfg.path, path)).await?;
        f.seek(std::io::SeekFrom::Start(offset)).await?;
        let mut buf = vec![0; size as usize];
        f.read_exact(&mut buf).await?;
        Ok(buf)
    }

    // --- Dossiers ------------------------------------------------------------

    fn start_folder(self: &Arc<Self>, cfg: &FolderConfig) {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let watch_tx = tx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                let internal = ev.paths.iter().all(|p| p.to_string_lossy().ends_with(".syncfiles.tmp"));
                if !internal {
                    let _ = watch_tx.send(());
                }
            }
        })
        .and_then(|mut w| w.watch(&cfg.path, RecursiveMode::Recursive).map(|_| w))
        .map_err(|e| warn!("surveillance de {} impossible : {e}", cfg.path.display()))
        .ok();

        let index = Index::load(&self.index_path(&cfg.id));
        let (files, bytes) = index.stats();
        let folder = Arc::new(Folder {
            id: cfg.id.clone(),
            op: Default::default(),
            index: Mutex::new(index),
            remote: Default::default(),
            status: Mutex::new(FolderStatus { state: "idle".into(), files, bytes, ..Default::default() }),
            conflicts: Default::default(),
            pull_queued: Default::default(),
            scan_tx: tx.clone(),
            _watcher: Mutex::new(watcher),
        });
        self.folders.lock().insert(cfg.id.clone(), folder);

        let app = self.clone();
        let id = cfg.id.clone();
        tokio::spawn(async move {
            while rx.recv().await.is_some() {
                // Anti-rebond : on attend que l'activité disque se calme.
                tokio::time::sleep(Duration::from_millis(700)).await;
                while rx.try_recv().is_ok() {}
                if app.folder(&id).is_none() {
                    break;
                }
                app.scan_folder(&id).await;
            }
        });
        let _ = tx.send(());
    }

    async fn periodic_rescan(self: Arc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            for f in self.folders.lock().values() {
                let _ = f.scan_tx.send(());
            }
        }
    }

    // --- Points de restauration -----------------------------------------------------

    pub fn snapshots(&self, folder_id: &str) -> snapshot::Store {
        let root = self.config.lock().folder(folder_id).and_then(|f| f.snapshot_dir.clone());
        match root {
            Some(root) => snapshot::Store::at(root, folder_id),
            None => snapshot::Store::new(&self.opts.home, folder_id),
        }
    }

    /// Les points ne s'écrivent que si leur emplacement est joignable : un disque externe
    /// débranché ne doit pas se remplir à la place sur le disque système (ex. sous /Volumes).
    fn check_snapshot_dir(&self, folder_id: &str) -> Result<()> {
        let root = self.config.lock().folder(folder_id).and_then(|f| f.snapshot_dir.clone());
        match root {
            Some(root) if !root.is_dir() => bail!("Emplacement des versions introuvable : {} (disque débranché ?)", root.display()),
            _ => Ok(()),
        }
    }

    /// Change l'emplacement des points de restauration de `folder_id` et y déplace ceux
    /// qui existent déjà. `dir` vide : retour à l'emplacement par défaut.
    pub async fn move_snapshots(&self, folder_id: &str, dir: &str) -> Result<PathBuf> {
        let f = self.folder(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let root = if dir.trim().is_empty() {
            None
        } else {
            let root = expand_home(dir.trim());
            if !root.is_absolute() {
                bail!("Choisissez un chemin complet");
            }
            // Rangés dans un dossier synchronisé, les points seraient envoyés aux autres machines.
            if let Some(s) = self.config.lock().folders.iter().find(|s| root.starts_with(&s.path)) {
                bail!("Choisissez un emplacement en dehors du dossier synchronisé « {} »", s.label);
            }
            Some(root)
        };
        let _guard = f.op.lock().await;
        let from = self.snapshots(folder_id);
        let to = match &root {
            Some(r) => snapshot::Store::at(r, folder_id),
            None => snapshot::Store::new(&self.opts.home, folder_id),
        };
        let dest = to.dir().to_path_buf();
        if let Some(r) = &root {
            tokio::fs::create_dir_all(r).await.with_context(|| format!("Impossible de créer {}", r.display()))?;
        }
        tokio::task::spawn_blocking(move || from.move_to(&to)).await??;
        let label = {
            let mut c = self.config.lock();
            let cfg = c.folder_mut(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
            cfg.snapshot_dir = root;
            cfg.label.clone()
        };
        self.save_config();
        self.log_activity(&label, &dest.to_string_lossy(), "Versions déplacées", "");
        Ok(dest)
    }

    /// Un point automatique par heure et par dossier (s'il y a eu des changements),
    /// sur chaque machine qui en a une copie : on peut revenir en arrière n'importe où.
    async fn periodic_snapshots(self: Arc<Self>) {
        let mut checked: HashMap<String, i64> = HashMap::new();
        let mut last_prune = 0;
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            let (versions, folders) = {
                let c = self.config.lock();
                (c.versions, c.folders.clone())
            };
            if !versions.enabled {
                // Pas de nouveaux points, mais les anciens continuent d'expirer normalement.
                if now() - last_prune >= 3600 {
                    last_prune = now();
                    for cfg in &folders {
                        let store = self.snapshots(&cfg.id);
                        let days = cfg.snapshot_days;
                        let max = Some(versions.max_versions);
                        let res = tokio::task::spawn_blocking(move || if store.list().is_empty() { Ok(()) } else { store.prune(days, max) }).await;
                        if let Ok(Err(e)) = res {
                            warn!("ménage des versions de {} : {e:#}", cfg.label);
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
            let every = i64::from(versions.every_minutes.max(crate::config::VERSION_INTERVAL_MIN)) * 60;
            for cfg in folders.iter().filter(|f| !f.paused) {
                let last = self.snapshots(&cfg.id).list().first().map_or(0, |s| s.time);
                let last = last.max(checked.get(&cfg.id).copied().unwrap_or(0));
                if now() - last < every {
                    continue;
                }
                checked.insert(cfg.id.clone(), now());
                match self.create_snapshot(&cfg.id, snapshot::AUTO).await {
                    Ok(Some(s)) => info!("point de restauration {} pour {} ({} fichiers)", s.id, cfg.label, s.files),
                    Ok(None) => {}
                    Err(e) => warn!("point de restauration de {} : {e:#}", cfg.label),
                }
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    }

    /// État actuel du dossier sur le disque. `rehash_all` relit tous les fichiers
    /// (détecte aussi une corruption qui ne change ni la taille ni la date).
    async fn current_files(&self, f: &Folder, cfg: &FolderConfig, rehash_all: bool) -> Result<Vec<FileInfo>> {
        let prev = if rehash_all { Index::default() } else { f.index.lock().clone() };
        let root = cfg.path.clone();
        let me = self.identity.short;
        let base = prev.clone();
        let changed = tokio::task::spawn_blocking(move || index::scan(&root, &base, me)).await??;
        let mut files = prev.files;
        for c in changed {
            files.insert(c.path.clone(), c);
        }
        Ok(files.into_values().filter(|f| !f.deleted).collect())
    }

    pub async fn create_snapshot(&self, folder_id: &str, kind: &str) -> Result<Option<snapshot::Summary>> {
        let f = self.folder(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let _guard = f.op.lock().await;
        self.check_snapshot_dir(folder_id)?;
        let files = self.current_files(&f, &cfg, false).await?;
        let store = self.snapshots(folder_id);
        let (root, days, kind) = (cfg.path.clone(), cfg.snapshot_days, kind.to_string());
        let max = Some(self.config.lock().versions.max_versions);
        let summary = tokio::task::spawn_blocking(move || {
            let s = store.create(&root, &files, &kind)?;
            store.prune(days, max)?;
            Ok::<_, anyhow::Error>(s)
        })
        .await??;
        self.emit();
        Ok(summary)
    }

    pub async fn snapshot_diff(&self, folder_id: &str, version: &str) -> Result<snapshot::Diff> {
        let f = self.folder(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let manifest = self.snapshots(folder_id).load(version)?;
        let current = self.current_files(&f, &cfg, false).await?;
        Ok(snapshot::diff(&manifest, &current))
    }

    /// Rembobine le dossier vers `version` : met la synchro en pause, crée un point
    /// « avant restauration » pour pouvoir annuler, puis restaure. Les autres machines
    /// ne reçoivent la version restaurée qu'à la reprise de la synchro.
    pub async fn restore_snapshot(&self, folder_id: &str, version: &str) -> Result<snapshot::RestoreReport> {
        let f = self.folder(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        self.check_snapshot_dir(folder_id)?;
        self.snapshots(folder_id).load(version)?;
        self.update_folder(folder_id, None, Some(true), None)?;
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let _guard = f.op.lock().await;
        let store = self.snapshots(folder_id);
        let manifest = store.load(version)?;
        let version_time = manifest.summary.time;
        let current = self.current_files(&f, &cfg, true).await?;
        let root = cfg.path.clone();
        let report = tokio::task::spawn_blocking(move || {
            store.create(&root, &current, snapshot::BEFORE_RESTORE)?;
            store.restore(&manifest, &root, &current)
        })
        .await??;
        let when = chrono::DateTime::from_timestamp(version_time, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
            .unwrap_or_default();
        self.log_activity(&cfg.label, &format!("version du {when}"), "Version restaurée", "");
        Ok(report)
    }

    /// Copie la version `version` dans un nouveau dossier `dest`, sans toucher au dossier
    /// synchronisé : rien n'est envoyé aux autres machines.
    pub async fn export_snapshot(&self, folder_id: &str, version: &str, dest: &str) -> Result<(PathBuf, snapshot::RestoreReport)> {
        let dest = expand_home(dest);
        if !dest.is_absolute() {
            bail!("Choisissez un chemin complet");
        }
        // Un dossier synchronisé (ou un de ses sous-dossiers) renverrait la copie aux autres machines.
        if let Some(f) = self.config.lock().folders.iter().find(|f| dest.starts_with(&f.path) || f.path.starts_with(&dest)) {
            bail!("Choisissez un emplacement en dehors du dossier synchronisé « {} »", f.label);
        }
        if dest.exists() && std::fs::read_dir(&dest).map(|mut d| d.next().is_some()).unwrap_or(true) {
            bail!("Ce dossier existe déjà et n'est pas vide : choisissez un nouveau nom");
        }
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let store = self.snapshots(folder_id);
        let manifest = store.load(version)?;
        let root = dest.clone();
        let report = tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&root).context("Impossible de créer le dossier")?;
            store.restore(&manifest, &root, &[])
        })
        .await??;
        self.log_activity(&cfg.label, &dest.to_string_lossy(), "Version récupérée", "");
        Ok((dest, report))
    }

    fn set_status(&self, f: &Folder, update: impl FnOnce(&mut FolderStatus)) {
        update(&mut f.status.lock());
        self.emit();
    }

    async fn scan_with_status(self: &Arc<Self>, folder: &Arc<Folder>, root: PathBuf, prev: Index, checkpoint: Option<PathBuf>) -> Result<Vec<FileInfo>> {
        self.set_status(folder, |s| {
            s.state = "scanning".into();
            s.error = None;
            s.scan_files = 0;
            s.scan_bytes = 0;
        });
        let app = self.clone();
        let f = folder.clone();
        let result = tokio::task::spawn_blocking(move || {
            let (mut files, mut bytes) = (0u64, 0u64);
            let mut last = std::time::Instant::now();
            index::scan_with_progress(&root, &prev, app.identity.short, checkpoint.as_deref(), |size| {
                files += 1;
                bytes += size;
                // Une notification par seconde suffit, même sur les petits fichiers.
                if last.elapsed() >= Duration::from_secs(1) {
                    app.set_status(&f, |s| {
                        s.scan_files = files;
                        s.scan_bytes = bytes;
                    });
                    last = std::time::Instant::now();
                }
            })
        })
        .await
        .context("Analyse interrompue")
        .and_then(|r| r);
        if let Err(e) = &result {
            self.set_status(folder, |s| {
                s.state = "error".into();
                s.error = Some(e.to_string());
                s.scan_files = 0;
                s.scan_bytes = 0;
            });
        }
        result
    }

    pub async fn scan_folder(self: &Arc<Self>, id: &str) {
        let Some(f) = self.folder(id) else { return };
        let Some(cfg) = self.folder_cfg(id) else { return };
        if cfg.paused {
            return;
        }
        let guard = f.op.lock().await;
        let prev = f.index.lock().clone();
        let Ok(changed) = self.scan_with_status(&f, cfg.path.clone(), prev, Some(self.checkpoint_path(id))).await else { return };
        let (files, bytes) = {
            let mut idx = f.index.lock();
            for e in &changed {
                idx.files.insert(e.path.clone(), e.clone());
            }
            if !changed.is_empty() || self.checkpoint_path(id).exists() {
                match idx.save(&self.index_path(id)) {
                    Ok(()) => self.clear_checkpoint(id),
                    Err(e) => warn!("sauvegarde de l'index : {e}"),
                }
            }
            idx.stats()
        };
        self.broadcast(id, &changed);
        self.set_status(&f, |s| {
            s.state = "idle".into();
            s.error = None;
            s.scan_files = 0;
            s.scan_bytes = 0;
            s.files = files;
            s.bytes = bytes;
        });
        drop(guard);
        // Des changements locaux peuvent débloquer des fichiers mis de côté.
        for link in cfg.links.iter().filter(|l| l.accepted) {
            self.schedule_pull(id, &link.device_id);
        }
    }

    /// Repart de zéro pour ce dossier, comme si le partage était nouveau : oublie l'index
    /// (y compris les suppressions mémorisées) et ce qu'on savait des autres machines,
    /// relit tout le dossier, puis se reconnecte pour échanger les listes complètes.
    /// Rien n'est supprimé : les fichiers identiques fusionnent sans transfert, les
    /// manquants sont récupérés, et chaque différence passe par la règle de conflit.
    pub async fn reset_folder(self: &Arc<Self>, id: &str) -> Result<()> {
        let f = self.folder(id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let cfg = self.folder_cfg(id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        if !cfg.path.is_dir() {
            bail!("Le dossier {} est introuvable", cfg.path.display());
        }
        let guard = f.op.lock().await;
        if cfg.paused {
            if let Some(c) = self.config.lock().folder_mut(id) {
                c.paused = false;
            }
            self.save_config();
        }
        f.remote.lock().clear();
        f.conflicts.lock().clear();
        let me = self.identity.short;
        self.clear_checkpoint(id);
        let mut files = self.scan_with_status(&f, cfg.path.clone(), Index::default(), None).await?;
        // Une version neuve plus grande que toutes nos anciennes : les vieilles suppressions
        // gardées par les autres machines ne l'emportent pas, et leurs propres modifications
        // restent concurrentes (fusion si identiques, règle de conflit sinon).
        let fresh = Vector(std::iter::once((me, now() as u64)).collect());
        for e in &mut files {
            e.version = fresh.clone();
        }
        let (n, bytes) = {
            let mut idx = f.index.lock();
            *idx = Index { files: files.into_iter().map(|e| (e.path.clone(), e)).collect() };
            if let Err(e) = idx.save(&self.index_path(id)) {
                warn!("sauvegarde de l'index : {e}");
            }
            idx.stats()
        };
        self.set_status(&f, |s| {
            *s = FolderStatus { state: "idle".into(), files: n, bytes, ..Default::default() };
        });
        drop(guard);

        // Reconnexion : chaque côté renvoie alors sa liste complète (voir `on_connected`).
        for link in cfg.links.iter().filter(|l| l.accepted) {
            if let Some(p) = self.peer(&link.device_id) {
                p.close.notify_one();
            }
        }
        let app = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            app.dial_now.notify_one();
        });
        self.log_activity(&cfg.label, "", "Synchronisation réinitialisée", "");
        Ok(())
    }

    fn schedule_pull(self: &Arc<Self>, folder_id: &str, peer_id: &str) {
        let Some(f) = self.folder(folder_id) else { return };
        if f.pull_queued.lock().insert(peer_id.to_string()) {
            let app = self.clone();
            let (fid, pid) = (folder_id.to_string(), peer_id.to_string());
            tokio::spawn(async move { app.pull_folder(&fid, &pid).await });
        }
    }

    async fn pull_folder(self: &Arc<Self>, folder_id: &str, peer_id: &str) {
        let Some(f) = self.folder(folder_id) else { return };
        let _guard = f.op.lock().await;
        f.pull_queued.lock().remove(peer_id);
        let Some(cfg) = self.folder_cfg(folder_id) else { return };
        if cfg.paused || cfg.mode == FolderMode::SendOnly || !cfg.path.is_dir() {
            return;
        }
        let Some(link) = cfg.link(peer_id).filter(|l| l.accepted).cloned() else { return };
        let Some(peer) = self.peer(peer_id) else { return };

        let remote: Vec<FileInfo> = f.remote.lock().get(peer_id).map(|m| m.values().cloned().collect()).unwrap_or_default();
        let mut changed = Vec::new();
        let mut fetches = Vec::new();
        let mut conflicts = Vec::new();
        let mut settled = HashSet::new();
        {
            let mut idx = f.index.lock();
            for r in &remote {
                let local = idx.files.get(&r.path).cloned();
                match decide(local.as_ref(), r, link.policy, cfg.mode) {
                    Action::Nothing => {
                        settled.insert(r.path.clone());
                    }
                    Action::Adopt(e) => {
                        settled.insert(r.path.clone());
                        idx.files.insert(e.path.clone(), e.clone());
                        changed.push(e);
                    }
                    Action::Fetch { remote, version, conflict_copy } => {
                        settled.insert(r.path.clone());
                        fetches.push((remote, version, conflict_copy));
                    }
                    Action::Conflict => conflicts.push(PendingConflict {
                        path: r.path.clone(),
                        peer_id: peer_id.to_string(),
                        local: local.unwrap(),
                        remote: r.clone(),
                    }),
                }
            }
        }
        {
            let mut pending = f.conflicts.lock();
            let before = pending.len();
            pending.retain(|c| !(c.peer_id == peer_id && (settled.contains(&c.path) || conflicts.iter().any(|n| n.path == c.path))));
            let new = conflicts.iter().filter(|n| !pending.iter().any(|c| c.path == n.path)).count();
            pending.extend(conflicts);
            if new > 0 || pending.len() != before {
                self.emit();
            }
        }

        let mut rescan = false;
        let mut last_error = None;
        if !fetches.is_empty() {
            let need_bytes = fetches.iter().filter(|(r, _, _)| !r.deleted).map(|(r, _, _)| r.size).sum();
            let n = fetches.len() as u64;
            self.set_status(&f, |s| {
                s.state = "syncing".into();
                s.need_files = n;
                s.need_bytes = need_bytes;
                s.done_bytes = 0;
            });
            for (r, version, conflict_copy) in fetches {
                match self.apply_fetch(&f, &cfg, &peer, &r, version, conflict_copy).await {
                    Ok(Some(e)) => {
                        let kind = if r.deleted { "Supprimé" } else if conflict_copy { "Conflit — les deux gardés" } else { "Reçu" };
                        self.log_activity(&cfg.label, &r.path, kind, &peer.name);
                        rescan |= conflict_copy;
                        changed.push(e);
                    }
                    Ok(None) => rescan = true,
                    Err(e) => {
                        warn!("{} : {e}", r.path);
                        last_error = Some(format!("{} : {e}", r.path));
                    }
                }
                self.set_status(&f, |s| s.need_files = s.need_files.saturating_sub(1));
            }
        }

        let (files, bytes) = {
            let idx = f.index.lock();
            if !changed.is_empty() {
                if let Err(e) = idx.save(&self.index_path(folder_id)) {
                    warn!("sauvegarde de l'index : {e}");
                }
            }
            idx.stats()
        };
        self.broadcast(folder_id, &changed);
        let synced = !changed.is_empty();
        self.set_status(&f, |s| {
            s.state = if last_error.is_some() { "error".into() } else { "idle".into() };
            s.error = last_error;
            s.need_files = 0;
            s.need_bytes = 0;
            s.done_bytes = 0;
            s.files = files;
            s.bytes = bytes;
            if synced {
                s.last_sync = Some(now());
            }
        });
        if rescan {
            let _ = f.scan_tx.send(());
        }
    }

    /// Applique une version distante sur le disque. `None` si le fichier local a changé
    /// entre-temps (on laisse le prochain scan le prendre en compte).
    async fn apply_fetch(
        &self,
        f: &Folder,
        cfg: &FolderConfig,
        peer: &Peer,
        r: &FileInfo,
        version: index::Vector,
        conflict_copy: bool,
    ) -> Result<Option<FileInfo>> {
        let path = fs_path(&cfg.path, &r.path);
        let local = f.index.lock().files.get(&r.path).cloned();
        if !disk_matches(&path, local.as_ref()) {
            return Ok(None);
        }
        let mut reuse = local.filter(|l| !l.deleted).map(|l| (path.clone(), l));
        if conflict_copy && path.exists() {
            let copy = conflict_name(&path, &self.identity.id[..4]);
            tokio::fs::rename(&path, &copy).await?;
            if let Some(r) = reuse.as_mut() {
                r.0 = copy;
            }
        }
        if r.deleted {
            if path.exists() {
                tokio::fs::remove_file(&path).await?;
                remove_empty_parents(&cfg.path, &path);
            }
        } else {
            let tmp = tmp_path(&path);
            if let Err(e) = self.download(f, &cfg.id, peer, r, reuse, &path, &tmp).await {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(e);
            }
        }
        let mut entry = r.clone();
        entry.version = version;
        f.index.lock().files.insert(r.path.clone(), entry.clone());
        Ok(Some(entry))
    }

    #[allow(clippy::too_many_arguments)]
    async fn download(
        &self,
        f: &Folder,
        folder_id: &str,
        peer: &Peer,
        r: &FileInfo,
        reuse: Option<(PathBuf, FileInfo)>,
        path: &Path,
        tmp: &Path,
    ) -> Result<()> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        // Blocs déjà présents dans l'ancienne version locale : inutile de les retélécharger.
        let mut local_blocks: HashMap<[u8; 32], u64> = HashMap::new();
        let reuse_path = reuse.as_ref().map(|(p, _)| p.clone());
        if let Some((_, l)) = &reuse {
            for (i, b) in l.blocks.iter().enumerate() {
                local_blocks.entry(b.hash).or_insert((i * BLOCK_SIZE) as u64);
            }
        }
        let (lb, rp) = (&local_blocks, &reuse_path);
        let jobs: Vec<(usize, index::Block)> = r.blocks.iter().cloned().enumerate().collect();
        let mut blocks = stream::iter(jobs.into_iter().map(|(i, b)| async move {
            let local = match (lb.get(&b.hash), rp) {
                (Some(&off), Some(p)) => read_at(p, off, b.size).await.ok().filter(|d| blake3::hash(d).as_bytes() == &b.hash),
                _ => None,
            };
            let data = match local {
                Some(d) => d,
                None => peer.request(folder_id, &r.path, (i * BLOCK_SIZE) as u64, b.size).await?,
            };
            if blake3::hash(&data).as_bytes() != &b.hash {
                bail!("bloc corrompu");
            }
            Ok::<_, anyhow::Error>(data)
        }))
        .buffered(8);

        let mut out = tokio::fs::File::create(tmp).await?;
        while let Some(data) = blocks.next().await {
            let data = data?;
            out.write_all(&data).await?;
            let n = data.len() as u64;
            self.set_status(f, |s| s.done_bytes += n);
        }
        out.flush().await?;
        out.sync_all().await?;
        drop(out);
        let mtime = filetime::FileTime::from_unix_time(r.mtime.div_euclid(1_000_000_000), r.mtime.rem_euclid(1_000_000_000) as u32);
        filetime::set_file_mtime(tmp, mtime)?;
        tokio::fs::rename(tmp, path).await?;
        Ok(())
    }

    pub async fn add_folder(self: &Arc<Self>, label: &str, path: &str, mode: FolderMode) -> Result<String> {
        let path = expand_home(path);
        if !path.is_absolute() {
            bail!("Choisissez un chemin complet");
        }
        if self.config.lock().folders.iter().any(|f| f.path == path) {
            bail!("Ce dossier est déjà synchronisé");
        }
        tokio::fs::create_dir_all(&path).await.context("Impossible de créer le dossier")?;
        let label = if label.trim().is_empty() {
            path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Dossier".into())
        } else {
            label.trim().to_string()
        };
        let cfg = FolderConfig { id: random_id(), label, path, mode, paused: false, snapshot_days: 30, snapshot_dir: None, links: vec![] };
        self.config.lock().folders.push(cfg.clone());
        self.save_config();
        self.start_folder(&cfg);
        self.emit();
        Ok(cfg.id)
    }

    pub fn update_folder(&self, id: &str, label: Option<String>, paused: Option<bool>, mode: Option<FolderMode>) -> Result<()> {
        {
            let mut c = self.config.lock();
            let f = c.folder_mut(id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
            if let Some(l) = label.filter(|l| !l.trim().is_empty()) {
                f.label = l.trim().to_string();
            }
            if let Some(p) = paused {
                f.paused = p;
            }
            if let Some(m) = mode {
                f.mode = m;
            }
        }
        self.save_config();
        self.rescan(id);
        self.emit();
        Ok(())
    }

    pub fn remove_folder(&self, id: &str) -> Result<()> {
        let cfg = self.folder_cfg(id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        self.config.lock().folders.retain(|f| f.id != id);
        self.save_config();
        self.folders.lock().remove(id);
        let _ = std::fs::remove_file(self.index_path(id));
        self.clear_checkpoint(id);
        for link in &cfg.links {
            if let Some(p) = self.peer(&link.device_id) {
                p.send(Msg::Unshare { folder_id: id.into() });
            }
        }
        self.emit();
        Ok(())
    }

    pub fn rescan(&self, id: &str) {
        if let Some(f) = self.folder(id) {
            let _ = f.scan_tx.send(());
        }
    }

    pub fn share_folder(self: &Arc<Self>, folder_id: &str, device_id: &str, policy: ConflictPolicy) -> Result<()> {
        self.update_share(folder_id, device_id, policy, None)
    }

    pub fn update_share(self: &Arc<Self>, folder_id: &str, device_id: &str, policy: ConflictPolicy, previous: Option<ConflictPolicy>) -> Result<()> {
        let mut config = self.config.lock();
        if config.device(device_id).is_none() {
            bail!("Machine inconnue");
        }
        let mut next = config.clone();
        let f = next.folder_mut(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        // Une fenêtre restée ouverte ne doit ni recréer un partage ni écraser un choix distant.
        if let Some(expected) = previous {
            if f.link(device_id).map(|l| l.policy) != Some(expected) {
                bail!("Ce partage a changé. Rouvrez la règle pour voir le réglage actuel.");
            }
        }
        let link = match f.links.iter_mut().find(|l| l.device_id == device_id) {
            Some(l) => {
                if l.accepted {
                    l.change_policy(policy);
                } else {
                    l.policy = policy;
                }
                l.clone()
            }
            None => {
                let link = FolderLink { device_id: device_id.into(), policy, policy_revision: 0, accepted: false };
                f.links.push(link.clone());
                link
            }
        };
        let label = f.label.clone();
        next.save(&self.opts.home)?;
        *config = next;
        drop(config);
        if let Some(p) = self.peer(device_id) {
            if link.accepted {
                p.send_policy(folder_id, &link);
                self.schedule_pull(folder_id, device_id);
            } else {
                p.send(Msg::ShareOffer { folder_id: folder_id.into(), label, policy: policy.mirrored() });
            }
        }
        self.emit();
        Ok(())
    }

    pub fn unshare_folder(&self, folder_id: &str, device_id: &str) {
        self.drop_link(folder_id, device_id);
        if let Some(p) = self.peer(device_id) {
            p.send(Msg::Unshare { folder_id: folder_id.into() });
        }
        self.emit();
    }

    pub async fn accept_invitation(self: &Arc<Self>, device_id: &str, folder_id: &str, path: &str, policy: Option<ConflictPolicy>) -> Result<()> {
        let inv = self
            .invitations
            .lock()
            .iter()
            .find(|i| i.device_id == device_id && i.folder_id == folder_id)
            .cloned()
            .ok_or_else(|| anyhow!("Invitation introuvable"))?;
        let policy = policy.unwrap_or(inv.policy);
        let mut link = FolderLink { device_id: device_id.into(), policy, policy_revision: 0, accepted: true };
        if policy != inv.policy {
            link.change_policy(policy);
        }
        if let Some(existing) = self.folder_cfg(folder_id) {
            if let Some(f) = self.config.lock().folder_mut(&existing.id) {
                f.links.retain(|l| l.device_id != device_id);
                f.links.push(link.clone());
            }
            self.save_config();
        } else {
            let path = expand_home(path);
            if !path.is_absolute() {
                bail!("Choisissez un chemin complet");
            }
            if self.config.lock().folders.iter().any(|f| f.path == path) {
                bail!("Ce dossier est déjà synchronisé");
            }
            tokio::fs::create_dir_all(&path).await.context("Impossible de créer le dossier")?;
            let cfg = FolderConfig { id: folder_id.into(), label: inv.label.clone(), path, mode: FolderMode::SendReceive, paused: false, snapshot_days: 30, snapshot_dir: None, links: vec![link.clone()] };
            self.config.lock().folders.push(cfg.clone());
            self.save_config();
            self.start_folder(&cfg);
        }
        self.invitations.lock().retain(|i| !(i.device_id == device_id && i.folder_id == folder_id));
        if let Some(p) = self.peer(device_id) {
            p.send(Msg::ShareAccepted { folder_id: folder_id.into() });
            if policy != inv.policy {
                p.send_policy(folder_id, &link);
            }
            self.send_index(&p, folder_id);
        }
        self.log_activity(&inv.label, "", "Partage accepté", &inv.device_name);
        Ok(())
    }

    pub fn decline_invitation(&self, device_id: &str, folder_id: &str) {
        self.invitations.lock().retain(|i| !(i.device_id == device_id && i.folder_id == folder_id));
        if let Some(p) = self.peer(device_id) {
            p.send(Msg::ShareDeclined { folder_id: folder_id.into() });
        }
        self.emit();
    }

    /// Résout un conflit « Me demander » : `local`, `remote` ou `both`.
    pub async fn resolve_conflict(self: &Arc<Self>, folder_id: &str, path: &str, choice: &str) -> Result<()> {
        let f = self.folder(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let cfg = self.folder_cfg(folder_id).ok_or_else(|| anyhow!("Dossier introuvable"))?;
        let guard = f.op.lock().await;
        let pc = f.conflicts.lock().iter().find(|c| c.path == path).cloned().ok_or_else(|| anyhow!("Conflit déjà résolu"))?;
        let peer = self.peer(&pc.peer_id).ok_or_else(|| anyhow!("L'autre machine est hors ligne"))?;
        let local = f.index.lock().files.get(path).cloned().unwrap_or(pc.local.clone());
        let remote = f.remote.lock().get(&pc.peer_id).and_then(|m| m.get(path).cloned()).unwrap_or(pc.remote.clone());
        let version = local.version.merge(&remote.version).bump(self.identity.short);

        let entry = match choice {
            "local" => {
                let mut e = local.clone();
                e.version = version;
                f.index.lock().files.insert(path.to_string(), e.clone());
                Some(e)
            }
            "remote" | "both" => {
                let keep_copy = choice == "both" && !local.deleted && !remote.deleted;
                if choice == "both" && remote.deleted {
                    let mut e = local.clone();
                    e.version = version;
                    f.index.lock().files.insert(path.to_string(), e.clone());
                    Some(e)
                } else {
                    self.apply_fetch(&f, &cfg, &peer, &remote, version, keep_copy).await?
                }
            }
            _ => bail!("Choix inconnu"),
        };
        let Some(entry) = entry else { bail!("Le fichier vient de changer, réessayez dans un instant") };
        f.conflicts.lock().retain(|c| c.path != path);
        if let Err(e) = f.index.lock().save(&self.index_path(folder_id)) {
            warn!("sauvegarde de l'index : {e}");
        }
        self.broadcast(folder_id, &[entry]);
        drop(guard);
        self.log_activity(&cfg.label, path, "Conflit résolu", "");
        self.rescan(folder_id);
        Ok(())
    }

    // --- Vue d'ensemble pour l'interface --------------------------------------

    pub fn snapshot(&self) -> Value {
        let config = self.config.lock().clone();
        let online: HashSet<String> = self.peers.lock().keys().cloned().collect();
        let forgotten = self.forgotten.lock().clone();
        let control_in = self.control_in.lock().clone();
        let control_out = self.control_out.lock().clone();
        let control = |m: &HashMap<String, bool>, id: &str| match m.get(id) {
            Some(true) => "granted",
            Some(false) => "pending",
            None => "none",
        };
        let folders_rt = self.folders.lock().clone();

        let folders: Vec<Value> = config
            .folders
            .iter()
            .map(|f| {
                let status = folders_rt.get(&f.id).map(|r| r.status.lock().clone()).unwrap_or_default();
                let links: Vec<Value> = f
                    .links
                    .iter()
                    .map(|l| {
                        json!({
                            "device_id": l.device_id,
                            "name": config.device(&l.device_id).map(|d| d.name.clone()).unwrap_or_default(),
                            "online": online.contains(&l.device_id),
                            "policy": l.policy,
                            "accepted": l.accepted,
                        })
                    })
                    .collect();
                let store = self.snapshots(&f.id);
                let versions = store.list();
                json!({
                    "id": f.id, "label": f.label, "path": f.path, "mode": f.mode, "paused": f.paused,
                    "versions": versions.len(), "last_version": versions.first().map(|v| v.time),
                    "snapshot_days": f.snapshot_days,
                    "snapshot_dir": store.dir(), "snapshot_dir_custom": f.snapshot_dir.is_some(),
                    "status": status, "links": links,
                })
            })
            .collect();

        let devices: Vec<Value> = config
            .devices
            .iter()
            .map(|d| {
                let addr = self.peers.lock().get(&d.id).map(|p| p.addr.to_string()).or_else(|| d.addresses.first().cloned());
                json!({ "id": d.id, "name": d.name, "online": online.contains(&d.id), "address": addr, "forgotten": forgotten.contains(&d.id),
                    "control_out": control(&control_out, &d.id), "control_in": control(&control_in, &d.id) })
            })
            .collect();

        let discovered: Vec<Value> = self
            .discovered
            .lock()
            .iter()
            .filter(|(id, _)| config.device(id).is_none())
            .map(|(id, d)| json!({ "id": id, "name": d.name, "address": d.addrs.first().map(|a| a.to_string()) }))
            .collect();

        let pairings: Vec<Value> = self
            .pairings
            .lock()
            .iter()
            .map(|(id, p)| json!({ "device_id": id, "name": p.name, "code": p.code, "incoming": p.incoming, "address": p.addr.to_string() }))
            .collect();

        let mut conflicts = Vec::new();
        for f in &config.folders {
            if let Some(rt) = folders_rt.get(&f.id) {
                for c in rt.conflicts.lock().iter() {
                    let side = |x: &FileInfo| json!({ "size": x.size, "mtime": x.mtime / 1_000_000, "deleted": x.deleted });
                    conflicts.push(json!({
                        "folder_id": f.id, "folder": f.label, "path": c.path,
                        "peer_id": c.peer_id, "peer": self.device_name(&c.peer_id), "local": side(&c.local), "remote": side(&c.remote),
                    }));
                }
            }
        }

        let my_ip = local_ip_address::local_ip().ok().map(|ip| format!("{ip}:{}", self.sync_port()));
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "update": self.updates.status.lock().clone(),
            "me": { "id": self.identity.id, "name": config.name, "address": my_ip },
            "home": directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()),
            "autostart": crate::autostart::is_enabled(),
            "versions": config.versions,
            "folders": folders,
            "devices": devices,
            "discovered": discovered,
            "pairings": pairings,
            "invitations": *self.invitations.lock(),
            "conflicts": conflicts,
            "activity": *self.activity.lock(),
        })
    }
}

async fn read_at(path: &Path, offset: u64, size: u32) -> Result<Vec<u8>> {
    let mut f = tokio::fs::File::open(path).await?;
    f.seek(std::io::SeekFrom::Start(offset)).await?;
    let mut buf = vec![0; size as usize];
    f.read_exact(&mut buf).await?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::as_device_id;

    #[test]
    fn device_id_or_address() {
        assert_eq!(as_device_id("pbhz-ndsh-pjr3 34my").as_deref(), Some("PBHZNDSHPJR334MY"));
        assert!(as_device_id("192.168.1.20").is_none());
        assert!(as_device_id("192.168.1.20:22100").is_none());
        assert!(as_device_id("monpc.local").is_none());
        assert!(as_device_id("ABCD").is_none());
    }
}
