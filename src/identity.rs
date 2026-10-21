//! Identité de la machine : un certificat auto-signé dont l'empreinte est le Device ID.

use std::fs;
use std::path::Path;

use anyhow::Result;
use data_encoding::BASE32_NOPAD;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};

pub struct Identity {
    pub cert: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
    /// Identifiant lisible, ex. `ABCD-EFGH-...` (8 groupes de 4).
    pub id: String,
    /// Identifiant compact utilisé dans les version vectors.
    pub short: u64,
}

impl Identity {
    pub fn load_or_create(home: &Path) -> Result<Self> {
        let cert_path = home.join("cert.der");
        let key_path = home.join("key.der");
        if !cert_path.exists() || !key_path.exists() {
            let ck = rcgen::generate_simple_self_signed(vec!["syncfiles".to_string()])?;
            fs::write(&cert_path, ck.cert.der())?;
            fs::write(&key_path, ck.key_pair.serialize_der())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600))?;
            }
        }
        let cert = CertificateDer::from(fs::read(&cert_path)?);
        let key = PrivatePkcs8KeyDer::from(fs::read(&key_path)?);
        let id = device_id(&cert);
        Ok(Self { short: short_id(&id), cert, key, id })
    }

    pub fn key_der(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(self.key.clone_key())
    }
}

pub fn device_id(cert: &[u8]) -> String {
    let digest = Sha256::digest(cert);
    let encoded = BASE32_NOPAD.encode(&digest[..20]);
    encoded
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn short_id(id: &str) -> u64 {
    let digest = Sha256::digest(id.as_bytes());
    u64::from_be_bytes(digest[..8].try_into().unwrap())
}

/// Code à 6 chiffres identique sur les deux machines, à comparer lors de l'appairage.
pub fn pairing_code(a: &str, b: &str) -> String {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    let digest = Sha256::digest(format!("{x}|{y}").as_bytes());
    let n = u32::from_be_bytes(digest[..4].try_into().unwrap()) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_code_is_symmetric() {
        assert_eq!(pairing_code("AAAA", "BBBB"), pairing_code("BBBB", "AAAA"));
        assert_eq!(pairing_code("AAAA", "BBBB").len(), 7);
    }
}
