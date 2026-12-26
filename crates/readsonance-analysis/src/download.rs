//! Downloads a model file, and continues where an earlier try stopped.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use readsonance_models::files::ModelFile;
#[cfg(any(test, target_os = "android"))]
use reqwest::Certificate;
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, ClientBuilder, Response, StatusCode};
use rustls::crypto::{CryptoProvider, ring};
#[cfg(any(test, target_os = "android"))]
use rustls::pki_types::CertificateDer;
#[cfg(any(test, target_os = "android"))]
use rustls::pki_types::pem::PemObject;

use crate::AnalysisError;

/// End of the name of a file that is not complete.
const UNFINISHED: &str = ".part";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest silence in the middle of a file.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// The certificates that Android trusts, by the order in which the app looks for them. An update of
/// Google Play renews the first folder on newer versions.
#[cfg(target_os = "android")]
const SYSTEM_CERTIFICATES: [&str; 2] = [
    "/apex/com.android.conscrypt/cacerts",
    "/system/etc/security/cacerts",
];

/// A client that accepts only encrypted addresses, also after a redirection. It does not say which
/// app asks.
pub(crate) fn secure_client() -> Result<Client, AnalysisError> {
    let client = client().https_only(true);
    #[cfg(target_os = "android")]
    let client = client.tls_certs_only(certificates(SYSTEM_CERTIFICATES.map(Path::new))?);
    Ok(client.build()?)
}

pub(crate) fn client() -> ClientBuilder {
    install_provider();
    Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
}

/// The certificates in the first folder that has some. The verifier of Android itself needs Java
/// code and a set of its own, and these are the same files.
#[cfg(any(test, target_os = "android"))]
fn certificates<const FOLDERS: usize>(
    folders: [&Path; FOLDERS],
) -> Result<Vec<Certificate>, AnalysisError> {
    for folder in folders {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(source) => return Err(io(folder, source)),
        };
        let mut found = Vec::new();
        for entry in entries {
            let path = entry.map_err(|source| io(folder, source))?.path();
            let text = std::fs::read(&path).map_err(|source| io(&path, source))?;
            // One strange certificate would make the whole client fail.
            for certificate in CertificateDer::pem_slice_iter(&text).flatten() {
                let is_usable = rustls::RootCertStore::empty()
                    .add(certificate.clone())
                    .is_ok();
                if is_usable {
                    found.push(Certificate::from_der(&certificate)?);
                }
            }
        }
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Err(AnalysisError::Certificates)
}

#[expect(
    deprecated,
    reason = "ring has no post-quantum key exchange, and a public file with a known hash needs none"
)]
fn install_provider() {
    if CryptoProvider::get_default().is_none() {
        // It fails only when another thread was faster, and then there is a provider too.
        ring::default_provider().install_default().ok();
    }
}

/// Downloads a file to its place in the folder of the models, and checks its size and hash before
/// it gets its final name.
///
/// `progress` gets the number of bytes that are on the disk.
///
/// # Errors
///
/// The network, the disk or the check fails. After a problem of the network, the next call
/// continues.
pub async fn download(
    client: &Client,
    file: &ModelFile,
    folder: &Path,
    progress: impl Fn(u64),
) -> Result<(), AnalysisError> {
    let target = file.in_folder(folder);
    let part = unfinished(&target);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|source| io(parent, source))?;
    }
    let mut done = bytes_of(&part)?;
    if done > file.bytes {
        done = 0;
    }
    if done < file.bytes {
        fetch(client, file, &part, done, &progress).await?;
    }
    if file.verify_at(&part).is_err() {
        std::fs::remove_file(&part).map_err(|source| io(&part, source))?;
        return Err(AnalysisError::Damaged);
    }
    std::fs::rename(&part, &target).map_err(|source| io(&target, source))
}

/// Gets the bytes after `done` and adds them to the unfinished file.
async fn fetch(
    client: &Client,
    file: &ModelFile,
    part: &Path,
    done: u64,
    progress: &impl Fn(u64),
) -> Result<(), AnalysisError> {
    let mut request = client.get(file.url);
    if done > 0 {
        request = request.header(RANGE, format!("bytes={done}-"));
    }
    let mut answer = request.send().await?;
    let start = match answer.status() {
        StatusCode::OK => 0,
        StatusCode::PARTIAL_CONTENT if starts_at(&answer, done) => done,
        status => return Err(AnalysisError::Answer(status.as_u16())),
    };
    let mut output = open_part(part, start)?;
    let mut done = start;
    progress(done);
    while let Some(bytes) = answer.chunk().await? {
        done += bytes.len() as u64;
        if done > file.bytes {
            // The check of the size removes the file.
            break;
        }
        output
            .write_all(&bytes)
            .map_err(|source| io(part, source))?;
        progress(done);
    }
    output.sync_all().map_err(|source| io(part, source))
}

fn open_part(part: &Path, start: u64) -> Result<File, AnalysisError> {
    let mut options = OpenOptions::new();
    if start > 0 {
        options.append(true);
    } else {
        options.write(true).create(true).truncate(true);
    }
    options.open(part).map_err(|source| io(part, source))
}

fn starts_at(answer: &Response, start: u64) -> bool {
    answer
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|range| range.to_str().ok())
        .is_some_and(|range| range.starts_with(&format!("bytes {start}-")))
}

fn bytes_of(path: &Path) -> Result<u64, AnalysisError> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
        Err(source) => Err(io(path, source)),
    }
}

/// How many bytes of a file are already on the disk.
pub(crate) fn bytes_on_disk(file: &ModelFile, folder: &Path) -> u64 {
    let target = file.in_folder(folder);
    let bytes = |path: &Path| bytes_of(path).unwrap_or(0);
    bytes(&target).max(bytes(&unfinished(&target)))
}

fn unfinished(target: &Path) -> PathBuf {
    let mut name = OsString::from(target);
    name.push(UNFINISHED);
    PathBuf::from(name)
}

fn io(path: &Path, source: std::io::Error) -> AnalysisError {
    AnalysisError::Io {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread::JoinHandle;

    use base64::prelude::{BASE64_STANDARD, Engine};
    use rustls::pki_types::PrivateKeyDer;
    use rustls::{ServerConfig, ServerConnection};
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::testing::Folder;

    const CONTENT: &[u8] = b"the content of a model";

    /// Answers one request with fixed bytes, and returns the request.
    fn serve(answer: String, body: &'static [u8]) -> (ModelFile, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = String::new();
            let mut lines = BufReader::new(stream.try_clone().unwrap());
            while lines.read_line(&mut request).unwrap() > 2 {}
            stream.write_all(answer.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            request
        });
        let digest = Sha256::digest(CONTENT);
        let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let file = ModelFile {
            path: "model/file.bin",
            url: format!("http://{address}/file.bin").leak(),
            bytes: CONTENT.len() as u64,
            sha256: sha256.leak(),
        };
        (file, server)
    }

    fn header(status: &str, length: usize, more: &str) -> String {
        format!("HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close\r\n{more}\r\n")
    }

    #[tokio::test]
    async fn downloads_and_checks_a_file() {
        let folder = Folder::new();
        let (file, server) = serve(header("200 OK", CONTENT.len(), ""), CONTENT);
        let last = Cell::new(0);
        let client = client().build().unwrap();
        download(&client, &file, folder.path(), |done| last.set(done))
            .await
            .unwrap();
        assert_eq!(
            std::fs::read(file.in_folder(folder.path())).unwrap(),
            CONTENT
        );
        assert_eq!(last.get(), file.bytes);
        let request = server.join().unwrap().to_lowercase();
        assert!(!request.contains("user-agent"), "{request}");
    }

    #[tokio::test]
    async fn continues_after_a_lost_connection() {
        let folder = Folder::new();
        // The server promises everything and closes in the middle.
        let (file, server) = serve(header("200 OK", CONTENT.len(), ""), &CONTENT[..8]);
        let client = client().build().unwrap();
        let first = download(&client, &file, folder.path(), |_| {}).await;
        assert!(matches!(first, Err(AnalysisError::Network(_))));
        server.join().unwrap();
        assert_eq!(bytes_on_disk(&file, folder.path()), 8);

        let range = format!("content-range: bytes 8-21/{}\r\n", CONTENT.len());
        let answer = header("206 Partial Content", CONTENT.len() - 8, &range);
        let (rest, server) = serve(answer, &CONTENT[8..]);
        download(&client, &rest, folder.path(), |_| {})
            .await
            .unwrap();
        assert!(server.join().unwrap().contains("bytes=8-"));
        assert!(file.verify(folder.path()).is_ok());
    }

    #[tokio::test]
    async fn a_wrong_file_is_deleted() {
        let folder = Folder::new();
        let client = client().build().unwrap();
        for body in [
            b"the content of another".as_slice(),
            b"a much longer content than expected",
        ] {
            let (file, server) = serve(header("200 OK", body.len(), ""), body);
            let result = download(&client, &file, folder.path(), |_| {}).await;
            assert!(matches!(result, Err(AnalysisError::Damaged)));
            assert_eq!(bytes_on_disk(&file, folder.path()), 0);
            server.join().unwrap();
        }
    }

    #[tokio::test]
    async fn the_certificates_of_a_folder_are_the_only_ones_that_count() {
        install_provider();
        let known = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).unwrap();
        let other = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).unwrap();
        let folder = Folder::new();
        let missing = folder.path().join("missing");
        // The files of Android have a description after the certificate.
        let certificate = BASE64_STANDARD.encode(known.cert.der());
        let text = format!(
            "-----BEGIN CERTIFICATE-----\n{certificate}\n-----END CERTIFICATE-----\nVersion: 3\n"
        );
        std::fs::write(folder.path().join("00673b5b.0"), text).unwrap();
        std::fs::write(folder.path().join("strange.0"), "not a certificate").unwrap();
        let strange = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n";
        std::fs::write(folder.path().join("short.0"), strange).unwrap();

        let found = certificates([&missing, folder.path()]).unwrap();
        assert_eq!(found.len(), 1);
        let client = client()
            .https_only(true)
            .tls_certs_only(found)
            .build()
            .unwrap();
        for (server, is_trusted) in [(known, true), (other, false)] {
            let (address, server) = serve_encrypted(&server);
            let answer = client.get(address).send().await;
            assert_eq!(answer.is_ok(), is_trusted);
            server.join().unwrap();
        }

        let empty = Folder::new();
        assert!(matches!(
            certificates([&missing, empty.path()]),
            Err(AnalysisError::Certificates)
        ));
    }

    /// Answers one encrypted request, or none when the client does not trust the certificate.
    fn serve_encrypted(identity: &rcgen::CertifiedKey<rcgen::KeyPair>) -> (String, JoinHandle<()>) {
        let provider = CryptoProvider::get_default().unwrap();
        let key = PrivateKeyDer::try_from(identity.signing_key.serialize_der()).unwrap();
        let config = ServerConfig::builder_with_provider(Arc::clone(provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![identity.cert.der().clone()], key)
            .unwrap();
        let mut session = ServerConnection::new(Arc::new(config)).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("https://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut encrypted = rustls::Stream::new(&mut session, &mut stream);
            let mut request = [0; 1024];
            if encrypted.read(&mut request).is_ok() {
                encrypted
                    .write_all(header("200 OK", 0, "").as_bytes())
                    .unwrap();
            }
        });
        (address, server)
    }

    #[tokio::test]
    async fn the_app_never_downloads_without_encryption() {
        let folder = Folder::new();
        let file = ModelFile {
            path: "file.bin",
            url: "http://127.0.0.1:9/file.bin",
            bytes: 1,
            sha256: "",
        };
        let client = secure_client().unwrap();
        let result = download(&client, &file, folder.path(), |_| {}).await;
        assert!(matches!(result, Err(AnalysisError::Network(error)) if error.is_builder()));
    }
}
