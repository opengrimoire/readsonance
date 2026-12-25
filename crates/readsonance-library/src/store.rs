use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Limits;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use tokio::sync::watch;

use crate::clock::TimeSource;
use crate::error::LibraryError;
use crate::id::DeviceId;
use crate::music::MusicGate;

const DATABASE: &str = "library.db";
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);
/// One write and a few reads at the same time. Each connection has its own cache in memory.
const CONNECTIONS: u32 = 3;
/// Bytes in a page of a new database. Five analyses of a track fit in one, with little space lost.
const PAGE_SIZE: u32 = 8192;

/// The library of this device.
#[derive(Clone)]
pub struct Library {
    pub(crate) pool: SqlitePool,
    pub(crate) folder: PathBuf,
    pub(crate) device: DeviceId,
    pub(crate) limits: Limits,
    pub(crate) time: Arc<dyn TimeSource>,
    /// Only one command at a time changes the files of the books.
    pub(crate) files: Arc<tokio::sync::Mutex<()>>,
    pub(crate) music: Arc<MusicGate>,
    pub(crate) changed: watch::Sender<u64>,
}

impl Library {
    /// Opens the library of a folder, and creates it when it does not exist.
    ///
    /// # Errors
    ///
    /// The folder cannot be used, or the database is damaged or from a newer app.
    pub async fn open(
        folder: &Path,
        limits: Limits,
        time: impl TimeSource,
    ) -> Result<Self, LibraryError> {
        for name in [crate::books::BOOKS, crate::books::COVERS] {
            let path = folder.join(name);
            std::fs::create_dir_all(&path).map_err(|source| LibraryError::Io { path, source })?;
        }
        let options = SqliteConnectOptions::new()
            .filename(folder.join(DATABASE))
            .create_if_missing(true)
            .page_size(PAGE_SIZE)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(BUSY_TIMEOUT);
        let pool = SqlitePoolOptions::new()
            .max_connections(CONNECTIONS)
            .connect_with(options)
            .await?;
        sqlx::migrate!().run(&pool).await?;
        let this = sqlx::query("SELECT device, revision FROM this_device")
            .fetch_one(&pool)
            .await?;
        let device: String = this.try_get("device")?;
        let revision: i64 = this.try_get("revision")?;
        let library = Self {
            pool,
            folder: folder.to_owned(),
            device: DeviceId::try_from(device).map_err(|_| LibraryError::Value("device"))?,
            limits,
            time: Arc::new(time),
            files: Arc::default(),
            music: Arc::default(),
            changed: watch::Sender::new(revision.cast_unsigned()),
        };
        library.remove_unfinished_copies()?;
        Ok(library)
    }

    /// The ID of this device.
    pub fn device(&self) -> &DeviceId {
        &self.device
    }

    /// The time of this device, in milliseconds since 1970.
    pub fn now(&self) -> u64 {
        self.time.now()
    }

    /// Writes everything to the disk and closes the database.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}
