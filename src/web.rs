//! Interface web locale : fichiers statiques embarqués, API JSON et flux d'événements.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::app::App;
use crate::config::{ConflictPolicy, FolderMode};

#[derive(RustEmbed)]
#[folder = "ui/"]
struct Assets;

type AppState = State<Arc<App>>;

struct ApiError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

fn ok() -> ApiResult {
    Ok(Json(json!({ "ok": true })))
}

pub async fn serve(app: Arc<App>, listener: TcpListener) {
    let router = Router::new()
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/me", post(set_name))
        .route("/api/quit", post(quit))
        .route("/api/update/check", post(check_update))
        .route("/api/update/install", post(install_update))
        .route("/api/autostart", post(set_autostart))
        .route("/api/settings/versions", post(set_versions))
        .route("/api/browse", get(browse))
        .route("/api/folders", post(add_folder))
        .route("/api/folders/:id", post(update_folder).delete(remove_folder))
        .route("/api/folders/:id/share", post(share))
        .route("/api/folders/:id/unshare", post(unshare))
        .route("/api/folders/:id/rescan", post(rescan))
        .route("/api/folders/:id/open", post(open_folder))
        .route("/api/folders/:id/reset", post(reset_folder))
        .route("/api/folders/:id/versions", get(list_versions).post(create_version))
        .route("/api/folders/:id/versions/location", post(move_versions))
        .route("/api/folders/:id/versions/:version/diff", get(version_diff))
        .route("/api/folders/:id/versions/:version/restore", post(restore_version))
        .route("/api/folders/:id/versions/:version/export", post(export_version))
        .route("/api/devices/pair", post(pair))
        .route("/api/devices/:id", delete(remove_device))
        .route("/api/devices/:id/control", post(request_control).delete(end_control))
        .route("/api/devices/:id/control/respond", post(respond_control))
        .route("/api/devices/:id/browse", get(remote_browse))
        .route("/api/devices/:id/accept", post(remote_accept))
        .route("/api/devices/:id/pause", post(remote_pause))
        .route("/api/control/code", post(control_code))
        .route("/api/devices/:id/desktop", post(remote_desktop))
        .route("/api/pairings/:id", post(respond_pairing))
        .route("/api/invitations/accept", post(accept_invitation))
        .route("/api/invitations/decline", post(decline_invitation))
        .route("/api/conflicts/resolve", post(resolve_conflict))
        .fallback(static_file)
        .layer(middleware::from_fn(local_only))
        .with_state(app);
    if let Err(e) = axum::serve(listener, router).await {
        tracing::error!("serveur web : {e}");
    }
}

/// Protège contre le « DNS rebinding » : seule une page servie en local peut parler à l'API.
async fn local_only(req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let hostname = host.rsplit_once(':').map_or(host, |(h, _)| h);
    if matches!(hostname, "localhost" | "127.0.0.1" | "[::1]") {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "accès local uniquement").into_response()
    }
}

async fn static_file(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (path, file) = match Assets::get(path) {
        Some(f) => (path, f),
        None => ("index.html", Assets::get("index.html").expect("ui/index.html")),
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    ([(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, "no-cache".into())], file.data).into_response()
}

async fn state(State(app): AppState) -> Json<Value> {
    Json(app.snapshot())
}

async fn events(State(app): AppState) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(app.events.subscribe()).map(|_| Ok(Event::default().event("changed").data("1")));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn set_name(State(app): AppState, Json(b): Json<NameBody>) -> ApiResult {
    app.set_name(&b.name)?;
    ok()
}

async fn quit(State(app): AppState) -> ApiResult {
    app.quit();
    ok()
}

async fn check_update(State(app): AppState, Json(_): Json<Value>) -> ApiResult {
    Ok(Json(json!(crate::update::check(&app).await?)))
}

#[derive(Deserialize)]
struct InstallUpdate {
    version: String,
}

async fn install_update(State(app): AppState, Json(b): Json<InstallUpdate>) -> ApiResult {
    crate::update::install(app, b.version).await?;
    ok()
}

#[derive(Deserialize)]
struct AutostartBody {
    enabled: bool,
}

async fn set_autostart(State(app): AppState, Json(b): Json<AutostartBody>) -> ApiResult {
    app.set_autostart(b.enabled)?;
    ok()
}

#[derive(Deserialize)]
struct VersionsBody {
    enabled: bool,
    every_minutes: Option<u32>,
    max_versions: Option<u32>,
}

async fn set_versions(State(app): AppState, Json(b): Json<VersionsBody>) -> ApiResult {
    app.set_versions(b.enabled, b.every_minutes, b.max_versions)?;
    ok()
}

#[derive(Deserialize)]
struct BrowseQuery {
    path: Option<String>,
}

async fn browse(Query(q): Query<BrowseQuery>) -> ApiResult {
    Ok(Json(browse_dir(q.path).await?))
}

/// Sous-dossiers d'un chemin (vide : dossier personnel), avec les disques disponibles.
/// Sert aussi à la machine qui a la main sur celle-ci.
pub async fn browse_dir(path: Option<String>) -> anyhow::Result<Value> {
    let home = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from("/"));
    let path = match path.filter(|p| !p.trim().is_empty()) {
        Some(p) if p.starts_with('~') => home.join(p.trim_start_matches('~').trim_start_matches('/')),
        Some(p) => PathBuf::from(p),
        None => home.clone(),
    };
    // Un dossier pas encore créé (ex. « ~/Photos » proposé par défaut) : on ouvre son parent existant le plus proche.
    let wanted = path.clone();
    let mut path = path;
    let mut rd = loop {
        match tokio::fs::read_dir(&path).await {
            Ok(rd) => break rd,
            Err(_) => match path.parent() {
                Some(p) if tokio::fs::metadata(&path).await.is_err() => path = p.to_path_buf(),
                _ => anyhow::bail!("Impossible d'ouvrir {}", wanted.display()),
            },
        }
    };
    let mut dirs = Vec::new();
    while let Ok(Some(e)) = rd.next_entry().await {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if e.file_type().await.is_ok_and(|t| t.is_dir()) {
            dirs.push(json!({ "name": name, "path": e.path() }));
        }
    }
    dirs.sort_by_key(|d| d["name"].as_str().unwrap_or("").to_lowercase());
    let drives = tokio::task::spawn_blocking(drives).await.unwrap_or_default();
    Ok(json!({ "path": path, "parent": path.parent(), "home": home, "dirs": dirs, "drives": drives }))
}

/// Disques et volumes où l'on peut choisir un dossier, en plus du disque système.
#[cfg(windows)]
fn drives() -> Vec<Value> {
    (b'A'..=b'Z')
        .map(|l| format!("{}:\\", l as char))
        .filter(|root| std::fs::read_dir(root).is_ok())
        .map(|root| json!({ "name": format!("Disque {}", &root[..2]), "path": root }))
        .collect()
}

#[cfg(not(windows))]
fn drives() -> Vec<Value> {
    let mut out = vec![json!({ "name": "Disque système", "path": "/" })];
    let user = std::env::var("USER").unwrap_or_default();
    let mounts = if cfg!(target_os = "macos") {
        vec![PathBuf::from("/Volumes")]
    } else {
        vec![PathBuf::from("/media").join(&user), PathBuf::from("/run/media").join(&user), PathBuf::from("/media"), PathBuf::from("/mnt")]
    };
    for dir in mounts {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let path = e.path();
            // Sur macOS, le disque système apparaît aussi dans /Volumes, sous forme de lien vers /.
            if path.canonicalize().is_ok_and(|p| p == std::path::Path::new("/")) || !path.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || out.iter().any(|d| d["path"] == json!(path)) || path == PathBuf::from("/media").join(&user) {
                continue;
            }
            out.push(json!({ "name": name, "path": path }));
        }
    }
    out
}

#[derive(Deserialize)]
struct AddFolder {
    label: String,
    path: String,
    #[serde(default)]
    shares: Vec<ShareBody>,
    /// Emplacement des points de restauration (vide : par défaut).
    #[serde(default)]
    snapshot_dir: String,
}

async fn add_folder(State(app): AppState, Json(b): Json<AddFolder>) -> ApiResult {
    let id = app.add_folder(&b.label, &b.path, FolderMode::SendReceive).await?;
    if !b.snapshot_dir.trim().is_empty() {
        if let Err(e) = app.move_snapshots(&id, &b.snapshot_dir).await {
            let _ = app.remove_folder(&id);
            return Err(e.into());
        }
    }
    for s in b.shares {
        app.share_folder(&id, &s.device_id, s.policy)?;
    }
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct UpdateFolder {
    label: Option<String>,
    paused: Option<bool>,
    mode: Option<FolderMode>,
}

async fn update_folder(State(app): AppState, Path(id): Path<String>, Json(b): Json<UpdateFolder>) -> ApiResult {
    app.update_folder(&id, b.label, b.paused, b.mode)?;
    ok()
}

async fn remove_folder(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    app.remove_folder(&id)?;
    ok()
}

#[derive(Deserialize)]
struct ShareBody {
    device_id: String,
    policy: ConflictPolicy,
    previous_policy: Option<ConflictPolicy>,
}

async fn share(State(app): AppState, Path(id): Path<String>, Json(b): Json<ShareBody>) -> ApiResult {
    app.update_share(&id, &b.device_id, b.policy, b.previous_policy)?;
    ok()
}

#[derive(Deserialize)]
struct DeviceBody {
    device_id: String,
}

async fn unshare(State(app): AppState, Path(id): Path<String>, Json(b): Json<DeviceBody>) -> ApiResult {
    app.unshare_folder(&id, &b.device_id);
    ok()
}

async fn rescan(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    app.rescan(&id);
    ok()
}

async fn open_folder(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    let path = app.config.lock().folder(&id).map(|f| f.path.clone()).ok_or_else(|| anyhow::anyhow!("Dossier introuvable"))?;
    open::that_detached(path)?;
    ok()
}

async fn reset_folder(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    app.reset_folder(&id).await?;
    ok()
}

#[derive(Deserialize)]
struct LocationBody {
    #[serde(default)]
    path: String,
}

async fn move_versions(State(app): AppState, Path(id): Path<String>, Json(b): Json<LocationBody>) -> ApiResult {
    let path = app.move_snapshots(&id, &b.path).await?;
    Ok(Json(json!({ "path": path })))
}

async fn list_versions(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    let store = app.snapshots(&id);
    let (versions, usage) = tokio::task::spawn_blocking(move || (store.list(), store.disk_usage())).await?;
    Ok(Json(json!({ "versions": versions, "disk_usage": usage })))
}

async fn create_version(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    let s = app.create_snapshot(&id, crate::snapshot::MANUAL).await?;
    Ok(Json(json!({ "version": s })))
}

async fn version_diff(State(app): AppState, Path((id, version)): Path<(String, String)>) -> ApiResult {
    Ok(Json(json!(app.snapshot_diff(&id, &version).await?)))
}

async fn restore_version(State(app): AppState, Path((id, version)): Path<(String, String)>) -> ApiResult {
    Ok(Json(json!(app.restore_snapshot(&id, &version).await?)))
}

#[derive(Deserialize)]
struct ExportBody {
    path: String,
}

async fn export_version(State(app): AppState, Path((id, version)): Path<(String, String)>, Json(b): Json<ExportBody>) -> ApiResult {
    let (path, report) = app.export_snapshot(&id, &version, &b.path).await?;
    Ok(Json(json!({ "path": path, "written": report.written })))
}

#[derive(Deserialize)]
struct PairBody {
    device_id: Option<String>,
    address: Option<String>,
}

async fn pair(State(app): AppState, Json(b): Json<PairBody>) -> ApiResult {
    match (b.device_id, b.address) {
        (Some(id), _) => app.pair_with_device(&id).await?,
        (None, Some(addr)) => app.pair_with(&addr).await?,
        _ => return Err(anyhow::anyhow!("Indiquez une machine ou une adresse").into()),
    }
    ok()
}

async fn remove_device(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    app.remove_device(&id);
    ok()
}

#[derive(Deserialize, Default)]
struct ControlBody {
    #[serde(default)]
    code: Option<String>,
}

async fn request_control(State(app): AppState, Path(id): Path<String>, b: Option<Json<ControlBody>>) -> ApiResult {
    app.request_control(&id, b.unwrap_or_default().0.code)?;
    ok()
}

#[derive(Deserialize)]
struct DesktopBody {
    method: crate::remote_desktop::Method,
    #[serde(default)]
    rustdesk_id: Option<String>,
    #[serde(default)]
    user: Option<String>,
}

/// Ouvre le bureau à distance ; pour SSH, renvoie seulement la commande à taper.
async fn remote_desktop(State(app): AppState, Path(id): Path<String>, Json(b): Json<DesktopBody>) -> ApiResult {
    let ip = app.device_ip(&id).ok_or_else(|| anyhow::anyhow!("Adresse de cette machine inconnue"))?;
    if b.method == crate::remote_desktop::Method::Ssh {
        return Ok(Json(json!({ "command": crate::remote_desktop::ssh_command(ip, b.user.as_deref()), "address": ip.to_canonical() })));
    }
    let app2 = app.clone();
    let message = tokio::task::spawn_blocking(move || app2.open_remote_desktop(&id, b.method, b.rustdesk_id.as_deref())).await??;
    Ok(Json(json!({ "message": message, "address": ip.to_canonical() })))
}

async fn control_code(State(app): AppState) -> ApiResult {
    let (code, expires) = app.new_control_code();
    Ok(Json(json!({ "code": code, "expires": expires })))
}

#[derive(Deserialize)]
struct RemotePauseBody {
    folder_id: String,
    paused: bool,
}

async fn remote_pause(State(app): AppState, Path(id): Path<String>, Json(b): Json<RemotePauseBody>) -> ApiResult {
    app.remote_set_paused(&id, &b.folder_id, b.paused).await?;
    ok()
}

async fn end_control(State(app): AppState, Path(id): Path<String>) -> ApiResult {
    app.end_control(&id);
    ok()
}

async fn respond_control(State(app): AppState, Path(id): Path<String>, Json(b): Json<RespondBody>) -> ApiResult {
    app.respond_control(&id, b.accept)?;
    ok()
}

async fn remote_browse(State(app): AppState, Path(id): Path<String>, Query(q): Query<BrowseQuery>) -> ApiResult {
    Ok(Json(app.remote_browse(&id, &q.path.unwrap_or_default()).await?))
}

#[derive(Deserialize)]
struct RemoteAcceptBody {
    folder_id: String,
    path: String,
}

async fn remote_accept(State(app): AppState, Path(id): Path<String>, Json(b): Json<RemoteAcceptBody>) -> ApiResult {
    app.remote_accept(&id, &b.folder_id, &b.path).await?;
    ok()
}

#[derive(Deserialize)]
struct RespondBody {
    accept: bool,
}

async fn respond_pairing(State(app): AppState, Path(id): Path<String>, Json(b): Json<RespondBody>) -> ApiResult {
    app.respond_pairing(&id, b.accept)?;
    ok()
}

#[derive(Deserialize)]
struct InvitationBody {
    device_id: String,
    folder_id: String,
    #[serde(default)]
    path: String,
    policy: Option<ConflictPolicy>,
    #[serde(default)]
    snapshot_dir: String,
}

async fn accept_invitation(State(app): AppState, Json(b): Json<InvitationBody>) -> ApiResult {
    app.accept_invitation(&b.device_id, &b.folder_id, &b.path, b.policy).await?;
    if !b.snapshot_dir.trim().is_empty() {
        // Le dossier est déjà accepté : un emplacement refusé n'annule pas le partage.
        app.move_snapshots(&b.folder_id, &b.snapshot_dir).await.map_err(|e| e.context("Dossier ajouté, mais emplacement des versions refusé"))?;
    }
    ok()
}

async fn decline_invitation(State(app): AppState, Json(b): Json<InvitationBody>) -> ApiResult {
    app.decline_invitation(&b.device_id, &b.folder_id);
    ok()
}

#[derive(Deserialize)]
struct ResolveBody {
    folder_id: String,
    path: String,
    choice: String,
}

async fn resolve_conflict(State(app): AppState, Json(b): Json<ResolveBody>) -> ApiResult {
    app.resolve_conflict(&b.folder_id, &b.path, &b.choice).await?;
    ok()
}
