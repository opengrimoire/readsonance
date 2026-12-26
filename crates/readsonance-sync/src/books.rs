//! How the file of a book goes to another device of the person, when they ask for it there.

use std::io::{Seek, SeekFrom};

use readsonance_library::{BookId, Library, LibraryError, Stored};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::connection::close;
use crate::error::{Refusal, SyncError};
use crate::wire::{SMALL, receive, receive_bytes, send, send_bytes};

/// The bytes of a file in one message.
const PART: usize = 256 * 1024;

/// The first answer to a device that asks for a book.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum Parcel {
    /// The size of the whole file. The bytes that the other device lacks follow.
    Bytes(u64),
    /// The book is not here.
    None,
}

/// Sends the end of the file of a book, from the byte `from`.
pub(crate) async fn send_book(
    library: &Library,
    channel: &mut (impl AsyncRead + AsyncWrite + Unpin),
    book: &BookId,
    from: u64,
) -> Result<(), SyncError> {
    let (mut file, bytes) = match library.book_file(book).await {
        Ok(found) => found,
        Err(LibraryError::UnknownBook) => {
            send(channel, &Parcel::None).await?;
            close(channel).await;
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    file.seek(SeekFrom::Start(from.min(bytes)))?;
    let mut file = tokio::fs::File::from_std(file).take(bytes.saturating_sub(from));
    send(channel, &Parcel::Bytes(bytes)).await?;
    let mut part = Vec::with_capacity(PART);
    loop {
        part.clear();
        (&mut file).take(PART as u64).read_to_end(&mut part).await?;
        if part.is_empty() {
            break;
        }
        send_bytes(channel, &part).await?;
    }
    close(channel).await;
    Ok(())
}

/// Receives the rest of a book and gives it to the library. `from` bytes are here already.
/// `progress` gets the bytes that are here and the size of the file.
pub(crate) async fn receive_book(
    library: &Library,
    channel: &mut (impl AsyncRead + AsyncWrite + Unpin),
    book: &BookId,
    from: u64,
    mut progress: impl FnMut(u64, u64),
) -> Result<Stored, SyncError> {
    let Parcel::Bytes(bytes) = receive(channel, SMALL).await? else {
        return Err(SyncError::Refused(Refusal::NoBook));
    };
    if bytes > library.largest_book() {
        return Err(LibraryError::TooLarge {
            limit: library.largest_book(),
        }
        .into());
    }
    let (file, here) = library.arriving_file(book)?;
    if here != from || from > bytes {
        // What is here belongs to another file, or something else wrote it.
        file.set_len(0)?;
        return Err(SyncError::Wrong("size"));
    }
    let mut file = tokio::fs::File::from_std(file);
    let mut here = here;
    while here < bytes {
        progress(here, bytes);
        let part = receive_bytes(channel, PART).await?;
        here += part.len() as u64;
        if part.is_empty() || here > bytes {
            return Err(SyncError::Wrong("size"));
        }
        file.write_all(&part).await?;
        file.flush().await?;
    }
    progress(here, bytes);
    drop(file);
    Ok(library.finish_arrival(book).await?)
}
