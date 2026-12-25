use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The largest message, in bytes. Real ones are far smaller.
pub const LARGEST_FRAME: usize = 4096;

/// A message that did not arrive whole.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    /// The connection failed, or it closed in the middle of a message.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The message says that it is larger than [`LARGEST_FRAME`].
    #[error("a message of {0} bytes is too large")]
    TooLarge(usize),
}

/// Reads one message: its length in the byte order of the computer, and then its bytes. This is the
/// format of native messaging, and the link uses the same one. It gives nothing when the other side
/// closed.
///
/// # Errors
///
/// The message is too large, or it does not arrive whole.
pub async fn read_frame(
    reader: &mut (impl AsyncRead + Unpin),
) -> Result<Option<Vec<u8>>, FrameError> {
    let mut length = [0; 4];
    let first = reader.read(&mut length).await?;
    if first == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut length[first..]).await?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > LARGEST_FRAME {
        return Err(FrameError::TooLarge(length));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).await?;
    Ok(Some(bytes))
}

/// Writes one message.
///
/// # Errors
///
/// The message is too large, or the connection failed.
pub async fn write_frame(
    writer: &mut (impl AsyncWrite + Unpin),
    bytes: &[u8],
) -> Result<(), FrameError> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= LARGEST_FRAME)
        .ok_or(FrameError::TooLarge(bytes.len()))?;
    let mut frame = Vec::with_capacity(4 + bytes.len());
    frame.extend(length.to_ne_bytes());
    frame.extend(bytes);
    writer.write_all(&frame).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_what_it_writes() {
        let mut stream = Vec::new();
        for bytes in [&b"one"[..], b"", &[7; LARGEST_FRAME]] {
            write_frame(&mut stream, bytes).await.unwrap();
        }
        let mut reader = &stream[..];
        assert_eq!(read_frame(&mut reader).await.unwrap().unwrap(), b"one");
        assert_eq!(read_frame(&mut reader).await.unwrap().unwrap(), b"");
        assert_eq!(
            read_frame(&mut reader).await.unwrap().unwrap().len(),
            LARGEST_FRAME
        );
        assert_eq!(read_frame(&mut reader).await.unwrap(), None);
    }

    #[tokio::test]
    async fn refuses_a_message_that_is_too_large_or_cut() {
        let mut stream = Vec::new();
        let result = write_frame(&mut stream, &[0; LARGEST_FRAME + 1]).await;
        assert!(matches!(result, Err(FrameError::TooLarge(_))));
        assert!(stream.is_empty());

        let huge = u32::MAX.to_ne_bytes();
        let result = read_frame(&mut &huge[..]).await;
        assert!(matches!(result, Err(FrameError::TooLarge(_))));

        let mut cut = 10_u32.to_ne_bytes().to_vec();
        cut.extend(b"short");
        assert!(matches!(
            read_frame(&mut &cut[..]).await,
            Err(FrameError::Io(_))
        ));
        assert!(matches!(
            read_frame(&mut &cut[..2]).await,
            Err(FrameError::Io(_))
        ));
    }
}
