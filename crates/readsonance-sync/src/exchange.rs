//! How two devices give each other what they lack.
//!
//! One takes and the other gives, and then they change places. The one that takes says how far it
//! has read, so it gets only what is new, and a connection that ends in the middle loses nothing.

use readsonance_library::{BookId, Library, LibraryError, Merged, Page, Peer};
use readsonance_scenes::{CueSheet, method};
use serde::{Deserialize, Serialize};

use crate::connection::{Channel, close};
use crate::error::SyncError;
use crate::wire::{LARGE, SMALL, receive, send};

/// What the device that takes asks for.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum Ask {
    /// The changes after a revision of the other device. The answer is a [`Page`].
    Changes { since: u64 },
    /// The books with a cue sheet of this method. The answer is a list.
    Sheets { method: u32 },
    /// One of those cue sheets. The answer is the sheet, or nothing if it is gone.
    Sheet { method: u32, book: BookId },
    /// Nothing else.
    Done,
}

/// What an exchange changed on this device. It also counts when the exchange failed later.
#[derive(Clone, Debug, Default)]
pub struct Exchanged {
    /// What came of the changes of the other device.
    pub merged: Merged,
    /// The books that got a cue sheet.
    pub sheets: Vec<BookId>,
    /// The revision of this device up to which the other one knows everything.
    pub known: Option<u64>,
}

/// Which device called the other. That one takes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Caller,
    Listener,
}

/// Exchanges everything that travels with a device that was welcome.
pub(crate) async fn exchange(
    library: &Library,
    peer: &Peer,
    channel: &mut Channel,
    turn: Turn,
    result: &mut Exchanged,
) -> Result<(), SyncError> {
    // Both devices agree on the time now, so a change from the future is an old mistake.
    library.repair_clock().await?;
    match turn {
        Turn::Caller => {
            take(library, peer, channel, result).await?;
            give(library, channel, result).await?;
        }
        Turn::Listener => {
            give(library, channel, result).await?;
            take(library, peer, channel, result).await?;
        }
    }
    library.synced_with(&peer.device).await?;
    close(channel).await;
    Ok(())
}

async fn give(
    library: &Library,
    channel: &mut Channel,
    result: &mut Exchanged,
) -> Result<(), SyncError> {
    loop {
        match receive(channel, SMALL).await? {
            Ask::Changes { since } => {
                let page = library.changes_since(since).await?;
                send(channel, &page).await?;
                result.known = Some(page.next);
            }
            Ask::Sheets { method } => {
                send(channel, &library.books_with_sheet(method).await?).await?;
            }
            Ask::Sheet { method, book } => {
                let sheet: Option<CueSheet> = library.cue_sheet(&book, method).await?;
                send(channel, &sheet).await?;
            }
            Ask::Done => return Ok(()),
        }
    }
}

async fn take(
    library: &Library,
    peer: &Peer,
    channel: &mut Channel,
    result: &mut Exchanged,
) -> Result<(), SyncError> {
    let mut since = peer.cursor;
    let mut has_restarted = false;
    loop {
        send(channel, &Ask::Changes { since }).await?;
        let page: Page = receive(channel, LARGE).await?;
        let (next, more) = (page.next, page.more);
        // A device that lost its data starts again from the beginning, but only once.
        let restarts = next <= since;
        if more && (page.changes.is_empty() || (restarts && has_restarted)) {
            return Err(SyncError::Wrong("page"));
        }
        has_restarted |= restarts;
        let merged = library.merge(&peer.device, page).await?;
        if let Some(known) = &mut result.known {
            // What came from the other device is not new for it.
            *known += merged.accepted;
        }
        result.merged.add(merged);
        if !more {
            break;
        }
        since = next;
    }
    take_sheets(library, channel, result).await?;
    send(channel, &Ask::Done).await
}

/// Takes the cue sheets of the books that are here, so that only one device has to analyze them.
async fn take_sheets(
    library: &Library,
    channel: &mut Channel,
    result: &mut Exchanged,
) -> Result<(), SyncError> {
    let method = method();
    let missing = library.books_without_sheet(method).await?;
    if missing.is_empty() {
        return Ok(());
    }
    send(channel, &Ask::Sheets { method }).await?;
    let there: Vec<BookId> = receive(channel, LARGE).await?;
    for book in missing.into_iter().filter(|book| there.contains(book)) {
        let ask = Ask::Sheet {
            method,
            book: book.clone(),
        };
        send(channel, &ask).await?;
        let Some(sheet) = receive::<Option<CueSheet>>(channel, LARGE).await? else {
            continue;
        };
        let sections = match library.contents(&book).await {
            Ok(contents) => contents.sections,
            // The person removed it a moment ago.
            Err(LibraryError::UnknownBook) => continue,
            Err(error) => return Err(error.into()),
        };
        let lengths: Vec<u32> = sections.iter().map(|section| section.length).collect();
        // A sheet that does not fit the book is of no use, but the rest of the exchange is.
        if sheet.method != method || !sheet.is_sound(&lengths) {
            continue;
        }
        library.save_cue_sheet(&book, method, &sheet).await?;
        result.sheets.push(book);
    }
    Ok(())
}
