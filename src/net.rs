//! Réseau pair-à-pair : TLS mutuel, protocole binaire et cycle de vie d'une connexion.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tracing::{debug, info, warn};

use crate::app::{App, Pairing, Peer};
use crate::config::ConflictPolicy;
use crate::identity::{device_id, pairing_code, Identity};
use crate::index::FileInfo;

const MAX_FRAME: usize = 32 * 1024 * 1024;
pub const INDEX_CHUNK: usize = 500;

#[derive(Serialize, Deserialize, Debug)]
pub enum Msg {
    Hello { name: String, port: u16 },
    PairRequest,
    PairAccepted,
    PairRejected,
    Ping,
    ShareOffer { folder_id: String, label: String, policy: ConflictPolicy },
    ShareAccepted { folder_id: String },
    ShareDeclined { folder_id: String },
    Unshare { folder_id: String },
    PolicyUpdate {
        folder_id: String,
        policy: ConflictPolicy,
        #[serde(skip)] // Extension facultative de la trame, voir write_msg et read_msg.
        revision: u64,
    },
    Index { folder_id: String, files: Vec<FileInfo>, reset: bool },
    Request { id: u64, folder_id: String, path: String, offset: u64, size: u32 },
    Response {
        id: u64,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
        error: Option<String>,
    },
    // Prise de main : une machine demande à choisir des emplacements à la place de l'autre.
    // Ajoutés en fin d'énumération pour ne pas décaler les messages existants.
    /// `code` : code d'accès créé sur l'autre machine (`syncfiles control code`) ; accorde la main sans confirmation.
    ControlRequest { code: Option<String> },
    ControlReply { granted: bool },
    ControlEnd,
    /// Liste les sous-dossiers d'un chemin de la machine contrôlée (réponse : `Response`, JSON).
    Browse { id: u64, path: String },
    /// Accepte, sur la machine contrôlée, une invitation de la machine qui contrôle (réponse : `Response`).
    RemoteAccept { id: u64, folder_id: String, path: String },
    /// Met en pause ou relance, sur la machine contrôlée, un dossier partagé avec la machine qui contrôle.
    RemotePause { id: u64, folder_id: String, paused: bool },
}

pub async fn write_msg<W: AsyncWrite + Unpin>(w: &mut W, m: &Msg) -> Result<()> {
    let mut bytes = postcard::to_stdvec(m)?;
    // Les anciennes versions lisent le même message et ignorent les octets de fin.
    if let Msg::PolicyUpdate { revision, .. } = m {
        bytes.extend_from_slice(&revision.to_le_bytes());
    }
    w.write_u32(bytes.len() as u32).await?;
    w.write_all(&bytes).await?;
    w.flush().await?;
    Ok(())
}

pub async fn read_msg<R: AsyncRead + Unpin>(r: &mut R) -> Result<Msg> {
    let n = r.read_u32().await? as usize;
    if n > MAX_FRAME {
        bail!("message trop gros ({n} octets)");
    }
    let mut buf = vec![0; n];
    r.read_exact(&mut buf).await?;
    let (mut msg, tail) = postcard::take_from_bytes(&buf)?;
    if let Msg::PolicyUpdate { revision, .. } = &mut msg {
        if !tail.is_empty() {
            *revision = u64::from_le_bytes(tail.try_into()?);
        }
    }
    Ok(msg)
}

// --- TLS ---------------------------------------------------------------------
// Le certificat n'est pas validé par une autorité : l'identité est son empreinte
// (Device ID), vérifiée après la poignée de main contre la liste des machines associées.
// Les signatures de la poignée de main restent vérifiées, ce qui prouve la détention de la clé.

#[derive(Debug)]
struct FingerprintOnly(Arc<CryptoProvider>);

impl ServerCertVerifier for FingerprintOnly {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for FingerprintOnly {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub fn tls_configs(identity: &Identity) -> Result<(TlsAcceptor, TlsConnector)> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(FingerprintOnly(provider.clone()));
    let server = ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(verifier.clone())
        .with_single_cert(vec![identity.cert.clone()], identity.key_der())?;
    let client = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(vec![identity.cert.clone()], identity.key_der())?;
    Ok((TlsAcceptor::from(Arc::new(server)), TlsConnector::from(Arc::new(client))))
}

fn peer_id(certs: Option<&[CertificateDer<'_>]>) -> Result<String> {
    let cert = certs.and_then(|c| c.first()).ok_or_else(|| anyhow!("aucun certificat présenté"))?;
    Ok(device_id(cert))
}

pub async fn accept_loop(app: Arc<App>, listener: TcpListener) {
    loop {
        let Ok((stream, addr)) = listener.accept().await else { continue };
        let app = app.clone();
        tokio::spawn(async move {
            let _ = stream.set_nodelay(true);
            let tls = match timeout(Duration::from_secs(10), app.acceptor.accept(stream)).await {
                Ok(Ok(tls)) => tls,
                _ => return,
            };
            let Ok(id) = peer_id(tls.get_ref().1.peer_certificates()) else { return };
            if let Err(e) = handle_conn(app, tls, id, addr, false, false).await {
                debug!("connexion entrante {addr} terminée : {e}");
            }
        });
    }
}

pub type ClientTls = tokio_rustls::client::TlsStream<TcpStream>;

/// Ouvre une connexion TLS et renvoie l'identifiant de la machine distante.
pub async fn connect(app: &App, addr: SocketAddr) -> Result<(ClientTls, String)> {
    let stream = timeout(Duration::from_secs(5), TcpStream::connect(addr))
        .await
        .map_err(|_| anyhow!("{addr} ne répond pas"))??;
    stream.set_nodelay(true)?;
    let name = ServerName::try_from("syncfiles")?;
    let tls = timeout(Duration::from_secs(10), app.connector.connect(name, stream))
        .await
        .map_err(|_| anyhow!("délai dépassé"))??;
    let id = peer_id(tls.get_ref().1.peer_certificates())?;
    if id == app.identity.id {
        bail!("c'est cette machine");
    }
    Ok((tls, id))
}

/// Déroule une connexion : salutations, appairage éventuel, puis session de synchro.
pub async fn handle_conn<S>(
    app: Arc<App>,
    stream: S,
    peer_id: String,
    addr: SocketAddr,
    outbound: bool,
    initiate_pairing: bool,
) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut rd, mut wr) = tokio::io::split(stream);
    write_msg(&mut wr, &Msg::Hello { name: app.name(), port: app.sync_port() }).await?;
    let Msg::Hello { name, port } = timeout(Duration::from_secs(10), read_msg(&mut rd)).await?? else {
        bail!("salutation attendue");
    };
    let listen_addr = SocketAddr::new(addr.ip(), port);

    let mut first = None;
    // On redemande l'association à une machine déjà connue quand elle nous a oubliés.
    if !app.is_trusted(&peer_id) || initiate_pairing {
        let code = pairing_code(&app.identity.id, &peer_id);
        if initiate_pairing {
            app.add_pairing(&peer_id, Pairing { name: name.clone(), addr: listen_addr, code, incoming: false, responder: None });
            write_msg(&mut wr, &Msg::PairRequest).await?;
            let reply = timeout(Duration::from_secs(300), read_msg(&mut rd)).await;
            app.remove_pairing(&peer_id);
            match reply {
                Ok(Ok(Msg::PairAccepted)) => app.add_device(&peer_id, &name, listen_addr),
                // Une machine qui nous connaît déjà ouvre directement la session.
                Ok(Ok(m)) if !matches!(m, Msg::PairRejected) => {
                    app.add_device(&peer_id, &name, listen_addr);
                    first = Some(m);
                }
                _ => {
                    app.log_activity("", "", "Association refusée", &name);
                    bail!("association refusée");
                }
            }
        } else {
            match timeout(Duration::from_secs(10), read_msg(&mut rd)).await {
                Ok(Ok(Msg::PairRequest)) => {}
                _ => {
                    // Prévient l'autre machine qu'elle doit redemander l'association.
                    let _ = write_msg(&mut wr, &Msg::PairRejected).await;
                    bail!("machine inconnue");
                }
            }
            let (tx, rx) = oneshot::channel();
            app.add_pairing(&peer_id, Pairing { name: name.clone(), addr: listen_addr, code, incoming: true, responder: Some(tx) });
            info!("demande d'association de {name} ({peer_id})");
            let accepted = tokio::select! {
                r = timeout(Duration::from_secs(300), rx) => matches!(r, Ok(Ok(true))),
                _ = read_msg(&mut rd) => false, // l'autre machine a abandonné
            };
            app.remove_pairing(&peer_id);
            if !accepted {
                let _ = write_msg(&mut wr, &Msg::PairRejected).await;
                bail!("association refusée");
            }
            app.add_device(&peer_id, &name, listen_addr);
            write_msg(&mut wr, &Msg::PairAccepted).await?;
        }
    } else {
        app.update_device_seen(&peer_id, &name, listen_addr);
    }

    run_session(app, peer_id, name, listen_addr, rd, wr, outbound, first).await
}

async fn run_session<R, W>(
    app: Arc<App>,
    peer_id: String,
    name: String,
    addr: SocketAddr,
    mut rd: R,
    mut wr: W,
    outbound: bool,
    first: Option<Msg>,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::unbounded_channel::<Msg>();
    let dialer = if outbound { app.identity.id.clone() } else { peer_id.clone() };
    let peer = Arc::new(Peer::new(peer_id.clone(), name.clone(), addr, dialer, tx, app.next_conn()));
    if !app.register_peer(peer.clone()) {
        return Ok(()); // une autre connexion vers cette machine est déjà active
    }
    info!("connecté à {name} ({addr})");

    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(30));
        loop {
            let msg = tokio::select! {
                m = rx.recv() => match m { Some(m) => m, None => break },
                _ = ping.tick() => Msg::Ping,
            };
            if write_msg(&mut wr, &msg).await.is_err() {
                break;
            }
        }
    });

    app.on_connected(&peer);
    if let Some(m) = first {
        app.handle_msg(&peer, m);
    }
    loop {
        let msg = tokio::select! {
            m = timeout(Duration::from_secs(90), read_msg(&mut rd)) => m,
            _ = peer.close.notified() => break,
        };
        match msg {
            Ok(Ok(m)) => app.handle_msg(&peer, m),
            Ok(Err(e)) => {
                debug!("lecture depuis {name} : {e}");
                break;
            }
            Err(_) => {
                warn!("{name} ne répond plus");
                break;
            }
        }
    }
    writer.abort();
    app.unregister_peer(&peer);
    info!("déconnecté de {name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn policy_frames_remain_compatible_with_unversioned_peers() {
        let policy = ConflictPolicy::PreferRemote;
        let msg = Msg::PolicyUpdate { folder_id: "test".into(), policy, revision: 42 };
        let mut frame = Vec::new();
        write_msg(&mut frame, &msg).await.unwrap();
        assert!(matches!(read_msg(&mut &frame[..]).await.unwrap(), Msg::PolicyUpdate { revision: 42, .. }));
        // La version 0.9 lit les deux premiers champs et ignore l'extension.
        let old: Msg = postcard::from_bytes(&frame[4..]).unwrap();
        assert!(matches!(old, Msg::PolicyUpdate { policy: ConflictPolicy::PreferRemote, revision: 0, .. }));
        let bytes = postcard::to_stdvec(&old).unwrap();
        let mut legacy = (bytes.len() as u32).to_be_bytes().to_vec();
        legacy.extend(bytes);
        assert!(matches!(read_msg(&mut &legacy[..]).await.unwrap(), Msg::PolicyUpdate { revision: 0, .. }));
    }
}
