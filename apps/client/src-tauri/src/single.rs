//! Keeps one running app for each person. Two apps would play two soundtracks, and only one could
//! talk with the browser. A second start gives its file to the first app and ends.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use readsonance_browser::{FrameError, Link, LinkError, connect, read_frame, write_frame};
use serde::{Deserialize, Serialize};
use tokio::time::{sleep, timeout};

/// The first app holds a lock on this file. The system releases it when the app ends, whatever the
/// reason.
const LOCK: &str = "lock";
/// How long the other side may take to send or to read the request.
const PATIENCE: Duration = Duration::from_secs(5);
/// The first app can still be starting, so the second one tries again.
const TRIES: usize = 20;
const PAUSE: Duration = Duration::from_millis(250);

/// What a second start asks from the first app.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// The file to open. Without one, the app only shows its window.
    file: Option<String>,
}

/// The proof that this app is the only one. Keep it while the app runs.
#[derive(Debug)]
pub struct First {
    /// Nothing, when the file system of the person has no locks.
    _lock: Option<File>,
    link: Link,
}

/// Becomes the first app, or gives the file to the one that runs. Then the answer is `None`, and
/// this app must end. `folder` belongs to this module alone.
///
/// # Errors
///
/// The folder cannot be used, or the first app does not answer.
pub async fn begin(folder: &Path, file: Option<&Path>) -> io::Result<Option<First>> {
    std::fs::create_dir_all(folder)?;
    let lock = File::create(folder.join(LOCK))?;
    let lock = match lock.try_lock() {
        Ok(()) => Some(lock),
        Err(TryLockError::WouldBlock) => {
            give(folder, file).await?;
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => {
            eprintln!("The app cannot know whether another one runs: {error}");
            None
        }
    };
    let link = Link::open(folder)?;
    Ok(Some(First { _lock: lock, link }))
}

async fn give(folder: &Path, file: Option<&Path>) -> io::Result<()> {
    let file = match file {
        // The first app can have another current folder.
        Some(file) => Some(std::path::absolute(file)?.to_string_lossy().into_owned()),
        None => None,
    };
    let request = serde_json::to_vec(&Request { file })?;
    let mut tries = 0;
    loop {
        match send(folder, &request).await {
            Ok(()) => return Ok(()),
            Err(LinkError::Frame(error)) => return Err(io::Error::other(error)),
            Err(error) if tries == TRIES => return Err(io::Error::other(error)),
            Err(_) => {
                tries += 1;
                sleep(PAUSE).await;
            }
        }
    }
}

async fn send(folder: &Path, request: &[u8]) -> Result<(), LinkError> {
    let mut stream = connect(folder).await?;
    write_frame(&mut stream, request).await?;
    // The first app closes when it has the request. A pipe that closes first loses it.
    match timeout(PATIENCE, read_frame(&mut stream)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => Err(error.into()),
        Err(_) => Err(FrameError::from(io::Error::from(io::ErrorKind::TimedOut)).into()),
    }
}

impl First {
    /// Waits for the next start of the app, and gives its file.
    pub async fn next(&mut self) -> Option<PathBuf> {
        loop {
            match self.accept().await {
                Ok(Some(request)) => return request.file.map(PathBuf::from),
                Ok(None) => {}
                Err(error) => {
                    eprintln!("A second start of the app cannot be heard: {error}");
                    sleep(PATIENCE).await;
                }
            }
        }
    }

    /// The answer is `None` for a program that does not say what the app expects.
    async fn accept(&mut self) -> io::Result<Option<Request>> {
        let mut stream = self.link.accept().await?;
        if !self.link.is_known(&mut stream).await {
            return Ok(None);
        }
        let Ok(Ok(Some(bytes))) = timeout(PATIENCE, read_frame(&mut stream)).await else {
            return Ok(None);
        };
        Ok(serde_json::from_slice(&bytes).ok())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use super::*;

    #[tokio::test]
    async fn a_second_start_gives_its_file_to_the_first() {
        let folder =
            std::env::temp_dir().join(format!("readsonance-single-{}", std::process::id()));
        let file = std::env::temp_dir().join("a book.epub");
        let mut first = begin(&folder, None).await.unwrap().unwrap();
        for file in [Some(file.as_path()), None] {
            let (second, asked) = tokio::join!(begin(&folder, file), first.next());
            assert!(second.unwrap().is_none());
            assert_eq!(asked.as_deref(), file);
        }
        // The next app is the first one again.
        drop(first);
        assert!(begin(&folder, None).await.unwrap().is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
