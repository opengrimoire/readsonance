//! The key and the certificate that say which device this is.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use readsonance_library::{Fingerprint, LibraryError};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};

use crate::error::SyncError;

/// The name in every certificate. It is the same everywhere, because a person can see a
/// certificate on the network, and it must not say whose device it is.
const COMMON_NAME: &str = "Device";
/// The largest file with a key, in bytes. A real one has about 500.
const LARGEST_FILE: u64 = 16 * 1024;
/// The bytes that hold the length of the key in the file.
const LENGTH: usize = size_of::<u32>();

/// Who this device is for the others. Whoever has the key can speak as this device, so it never
/// leaves the device.
pub struct Identity {
    certificate: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
    fingerprint: Fingerprint,
}

impl Identity {
    /// Reads the identity from its file, or makes a new one if there is no file or it is damaged.
    /// The other devices do not know a new identity, so the person has to pair them again.
    ///
    /// # Errors
    ///
    /// The file cannot be read or written, or the key cannot be made.
    pub fn open(path: &Path) -> Result<Self, SyncError> {
        let failed = |source| SyncError::File {
            path: path.to_owned(),
            source,
        };
        match File::open(path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(LARGEST_FILE)
                    .read_to_end(&mut bytes)
                    .map_err(failed)?;
                if let Some(identity) = Self::from_bytes(&bytes)? {
                    return Ok(identity);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }
        let identity = Self::generate()?;
        identity.save(path).map_err(failed)?;
        Ok(identity)
    }

    /// The hash of the certificate. The other devices know this one by it.
    pub fn fingerprint(&self) -> &Fingerprint {
        &self.fingerprint
    }

    pub(crate) fn certificate(&self) -> CertificateDer<'static> {
        self.certificate.clone()
    }

    pub(crate) fn key(&self) -> PrivateKeyDer<'static> {
        self.key.clone_key().into()
    }

    fn generate() -> Result<Self, SyncError> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
        let mut parameters = CertificateParams::default();
        let mut name = DistinguishedName::new();
        name.push(DnType::CommonName, COMMON_NAME);
        parameters.distinguished_name = name;
        let certificate = parameters.self_signed(&key)?.der().clone();
        Ok(Self {
            fingerprint: fingerprint_of(&certificate)?,
            certificate,
            key: PrivatePkcs8KeyDer::from(key.serialize_der()),
        })
    }

    /// The length of the key, the key and the certificate. They share a file, so a crash cannot
    /// leave a key with the certificate of another.
    fn to_bytes(&self) -> Vec<u8> {
        let key = self.key.secret_pkcs8_der();
        let length = u32::try_from(key.len()).unwrap_or(u32::MAX);
        [&length.to_be_bytes(), key, self.certificate.as_ref()].concat()
    }

    /// Nothing when the bytes are not a key with its certificate.
    fn from_bytes(bytes: &[u8]) -> Result<Option<Self>, SyncError> {
        let parts = bytes
            .split_first_chunk::<LENGTH>()
            .and_then(|(length, rest)| rest.split_at_checked(u32::from_be_bytes(*length) as usize));
        let Some((key, certificate)) = parts else {
            return Ok(None);
        };
        let certificate = CertificateDer::from(certificate.to_vec());
        let identity = Self {
            fingerprint: fingerprint_of(&certificate)?,
            certificate,
            key: PrivatePkcs8KeyDer::from(key.to_vec()),
        };
        // This fails when the key does not belong to the certificate.
        Ok(crate::tls::acceptor(&identity).is_ok().then_some(identity))
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut random = [0; 8];
        getrandom::fill(&mut random)?;
        let part = path.with_extension(format!("{:016x}.part", u64::from_be_bytes(random)));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let written = options.open(&part).and_then(|mut file| {
            file.write_all(&self.to_bytes())?;
            file.sync_all()?;
            std::fs::rename(&part, path)
        });
        if written.is_err() && part.exists() {
            std::fs::remove_file(&part)?;
        }
        written
    }
}

/// The hash that identifies a certificate.
pub(crate) fn fingerprint_of(certificate: &[u8]) -> Result<Fingerprint, SyncError> {
    let hash: String = Sha256::digest(certificate)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Fingerprint::try_from(hash).map_err(|_| LibraryError::Value("fingerprint").into())
}
