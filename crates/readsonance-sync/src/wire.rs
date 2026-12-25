//! Messages on a connection: the length in four bytes and then the content.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

use crate::error::SyncError;

/// The largest message of a device before this one knows who it is, in bytes.
pub(crate) const SMALL: usize = 4 * 1024;
/// The largest message of a paired device, in bytes. A page of changes and the cue sheet of a very
/// long book fit.
pub(crate) const LARGE: usize = 4 << 20;
/// How long a message can take.
const PATIENCE: Duration = Duration::from_secs(30);
/// The memory for a message before its bytes arrive. The length is only a promise.
const FIRST_BUFFER: usize = 64 * 1024;

pub(crate) async fn send(
    stream: &mut (impl AsyncWrite + Unpin),
    message: &(impl Serialize + Sync),
) -> Result<(), SyncError> {
    send_bytes(stream, &serde_json::to_vec(message)?).await
}

pub(crate) async fn send_bytes(
    stream: &mut (impl AsyncWrite + Unpin),
    bytes: &[u8],
) -> Result<(), SyncError> {
    let length = u32::try_from(bytes.len()).map_err(|_| SyncError::TooLarge { limit: LARGE })?;
    let write = async {
        stream.write_all(&length.to_be_bytes()).await?;
        stream.write_all(bytes).await?;
        stream.flush().await
    };
    timeout(PATIENCE, write)
        .await
        .map_err(|_| SyncError::Silence)??;
    Ok(())
}

pub(crate) async fn receive<T: DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<T, SyncError> {
    Ok(serde_json::from_slice(
        &receive_bytes(stream, limit).await?,
    )?)
}

pub(crate) async fn receive_bytes(
    stream: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<Vec<u8>, SyncError> {
    let read = async {
        let length = stream.read_u32().await? as usize;
        if length > limit {
            return Err(SyncError::TooLarge { limit });
        }
        let mut bytes = Vec::with_capacity(length.min(FIRST_BUFFER));
        stream.take(length as u64).read_to_end(&mut bytes).await?;
        if bytes.len() < length {
            return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
        }
        Ok(bytes)
    };
    timeout(PATIENCE, read)
        .await
        .map_err(|_| SyncError::Silence)?
}
