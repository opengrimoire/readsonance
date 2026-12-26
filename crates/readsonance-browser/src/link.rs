use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use crate::frame::{FrameError, read_frame, write_frame};
use crate::mark::Mark;

/// Says where the app listens. Only the user can read it.
const FILE: &str = "link.json";
/// The largest size of that file.
const FILE_BYTES: u64 = 4096;
/// How long the other side may take to show the key.
const PATIENCE: Duration = Duration::from_secs(5);

/// One connection between the app and a native host.
#[cfg(unix)]
pub type Stream = tokio::net::UnixStream;
/// One connection between the app and a native host.
#[cfg(windows)]
pub type Stream = system::Stream;

#[derive(Serialize, Deserialize)]
struct Place {
    address: String,
    key: String,
}

/// The place where the running app waits for native hosts.
///
/// The host finds it in a file that only the user can read. The file has a key too, and the app
/// says nothing before it gets that key. So a program of another user learns nothing, even where
/// the system lets it connect.
#[derive(Debug)]
pub struct Link {
    key: Mark,
    listener: system::Listener,
}

impl Link {
    /// Starts to listen. `folder` belongs to the link alone.
    ///
    /// # Errors
    ///
    /// The folder cannot be used, or the system does not let the app listen.
    pub fn open(folder: &Path) -> io::Result<Self> {
        system::private_folder(folder)?;
        let key = Mark::new()?;
        let (listener, address) = system::Listener::open(folder)?;
        let place = Place {
            address,
            key: key.as_str().to_owned(),
        };
        system::write_private(&folder.join(FILE), &serde_json::to_vec(&place)?)?;
        Ok(Self { key, listener })
    }

    /// Waits for the next connection. Check it with [`Link::is_known`] before you use it.
    ///
    /// # Errors
    ///
    /// The system cannot accept connections now.
    pub async fn accept(&mut self) -> io::Result<Stream> {
        self.listener.accept().await
    }

    /// Whether the other side of a new connection knows the key. It has a short time to show it.
    pub async fn is_known(&self, stream: &mut Stream) -> bool {
        is_ours(stream, &self.key).await
    }

    /// The key that each connection must show.
    pub(crate) fn key(&self) -> &Mark {
        &self.key
    }
}

/// Whether the other side knows the key. It has a short time to show it.
pub(crate) async fn is_ours(stream: &mut Stream, key: &Mark) -> bool {
    let first = timeout(PATIENCE, read_frame(stream)).await;
    let Ok(Ok(Some(shown))) = first else {
        return false;
    };
    std::str::from_utf8(&shown).is_ok_and(|shown| key.is(shown))
}

/// The app is not there.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// The app never ran, or its file is damaged.
    #[error("the file {path} does not say where the app is: {reason}")]
    Place {
        /// The file.
        path: PathBuf,
        /// What is wrong.
        reason: io::Error,
    },
    /// The app does not run.
    #[error("the app does not answer: {0}")]
    Io(#[from] io::Error),
    /// The app did not take the key.
    #[error(transparent)]
    Frame(#[from] FrameError),
}

/// Connects to the app. `folder` is the one of [`Link::open`].
///
/// # Errors
///
/// The app does not run.
pub async fn connect(folder: &Path) -> Result<Stream, LinkError> {
    let path = folder.join(FILE);
    let place = read_place(&path).map_err(|reason| LinkError::Place { path, reason })?;
    let mut stream = system::connect(&place.address).await?;
    write_frame(&mut stream, place.key.as_bytes()).await?;
    Ok(stream)
}

fn read_place(path: &Path) -> io::Result<Place> {
    use std::io::Read as _;

    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(FILE_BYTES)
        .read_to_end(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(unix)]
mod system {
    use std::fs::{self, DirBuilder, OpenOptions, Permissions};
    use std::io::{self, Write as _};
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
    use std::path::Path;

    use tokio::net::{UnixListener, UnixStream};

    const SOCKET: &str = "link.sock";
    const ONLY_USER: u32 = 0o600;
    const ONLY_USER_FOLDER: u32 = 0o700;

    #[derive(Debug)]
    pub struct Listener(UnixListener);

    impl Listener {
        pub fn open(folder: &Path) -> io::Result<(Self, String)> {
            let path = folder.join(SOCKET);
            // A socket stays behind when the app is killed.
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let listener = UnixListener::bind(&path)?;
            fs::set_permissions(&path, Permissions::from_mode(ONLY_USER))?;
            let address = path.into_os_string().into_string().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidFilename, "the path is not UTF-8")
            })?;
            Ok((Self(listener), address))
        }

        pub async fn accept(&mut self) -> io::Result<UnixStream> {
            Ok(self.0.accept().await?.0)
        }
    }

    pub async fn connect(address: &str) -> io::Result<UnixStream> {
        UnixStream::connect(address).await
    }

    pub fn private_folder(folder: &Path) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(ONLY_USER_FOLDER)
            .create(folder)?;
        fs::set_permissions(folder, Permissions::from_mode(ONLY_USER_FOLDER))
    }

    pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let part = path.with_extension("part");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(ONLY_USER)
            .open(&part)?;
        file.write_all(bytes)?;
        drop(file);
        fs::rename(part, path)
    }
}

#[cfg(windows)]
mod system {
    use std::fs;
    use std::io;
    use std::path::Path;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };
    use tokio::time::{Duration, sleep};

    use crate::mark::Mark;

    /// Windows says this when every copy of a pipe is in use.
    const PIPE_BUSY: i32 = 231;
    const BUSY_PAUSE: Duration = Duration::from_millis(50);
    const BUSY_TRIES: usize = 40;

    /// One side of a pipe.
    #[derive(Debug)]
    pub enum Stream {
        App(NamedPipeServer),
        Host(NamedPipeClient),
    }

    impl AsyncRead for Stream {
        fn poll_read(
            self: Pin<&mut Self>,
            context: &mut Context<'_>,
            buffer: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let result = match self.get_mut() {
                Self::App(pipe) => Pin::new(pipe).poll_read(context, buffer),
                Self::Host(pipe) => Pin::new(pipe).poll_read(context, buffer),
            };
            match result {
                // A pipe says this when the other side closed. A socket says that it ended.
                Poll::Ready(Err(error)) if error.kind() == io::ErrorKind::BrokenPipe => {
                    Poll::Ready(Ok(()))
                }
                result => result,
            }
        }
    }

    impl AsyncWrite for Stream {
        fn poll_write(
            self: Pin<&mut Self>,
            context: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            match self.get_mut() {
                Self::App(pipe) => Pin::new(pipe).poll_write(context, bytes),
                Self::Host(pipe) => Pin::new(pipe).poll_write(context, bytes),
            }
        }

        fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
            match self.get_mut() {
                Self::App(pipe) => Pin::new(pipe).poll_flush(context),
                Self::Host(pipe) => Pin::new(pipe).poll_flush(context),
            }
        }

        fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
            match self.get_mut() {
                Self::App(pipe) => Pin::new(pipe).poll_shutdown(context),
                Self::Host(pipe) => Pin::new(pipe).poll_shutdown(context),
            }
        }
    }

    #[derive(Debug)]
    pub struct Listener {
        name: String,
        /// The copy of the pipe that waits for the next host.
        next: NamedPipeServer,
    }

    impl Listener {
        /// The name is new each time, so no other program can take it first.
        pub fn open(_folder: &Path) -> io::Result<(Self, String)> {
            let name = format!(r"\\.\pipe\readsonance-{}", Mark::new()?.as_str());
            let next = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&name)?;
            let listener = Self {
                name: name.clone(),
                next,
            };
            Ok((listener, name))
        }

        pub async fn accept(&mut self) -> io::Result<Stream> {
            let connected = self.next.connect().await;
            // A new copy also replaces a pipe that failed, so the next call does not fail with it.
            let next = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.name)?;
            let pipe = std::mem::replace(&mut self.next, next);
            connected.map(|()| Stream::App(pipe))
        }
    }

    pub async fn connect(address: &str) -> io::Result<Stream> {
        let mut tries = 0;
        loop {
            match ClientOptions::new().open(address) {
                Ok(pipe) => return Ok(Stream::Host(pipe)),
                Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < BUSY_TRIES => {
                    tries += 1;
                    sleep(BUSY_PAUSE).await;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// The data folder of a user is closed to other users.
    pub fn private_folder(folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)
    }

    pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let part = path.with_extension("part");
        fs::write(&part, bytes)?;
        fs::rename(part, path)
    }
}
