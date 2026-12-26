//! The one owner of the work with other devices. It decides when to listen, when to call and whom,
//! and it tells what the person sees.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use readsonance_library::{
    BookId, DeviceId, Library, LibraryError, Merged, Original, Peer, Stored, device_name,
};
use serde::Serialize;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio::task::{AbortHandle, Id, JoinSet};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::books::{receive_book, send_book};
use crate::connection::{Channel, Local, Purpose, Visit};
use crate::discovery::{Discovery, Found};
use crate::error::{Refusal, SyncError};
use crate::exchange::{Exchanged, Turn, exchange};
use crate::identity::Identity;
use crate::network::{Network, firewall_command};
use crate::pairing::{CODE_LIFE, Code, Invitations, Shown};

/// The port where devices listen. It is always the same, so that a rule of a firewall works.
pub const PORT: u16 = 41733;
/// How long the changes of the person wait for more before they travel.
const CALM: Duration = Duration::from_secs(5);
/// The pause after a device did not answer. Each new failure doubles it.
const FIRST_PAUSE: Duration = Duration::from_secs(60);
/// How often the pause can double.
const MOST_DOUBLES: u32 = 5;
/// How often this device calls again by itself.
const MOST_RETRIES: u32 = 2;
/// How long the search for the device with a code can take.
const SEARCH: Duration = Duration::from_secs(12);
/// The most devices that can visit at the same time.
const MOST_VISITS: usize = 16;
/// The most calls at the same time to addresses that say that they are a device.
const MOST_PROBES: usize = 8;
/// The most of those addresses that one search for a known device tries.
const MOST_TRIES: usize = 32;
/// The pause when the system cannot accept a connection.
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);
/// The most messages about the progress of downloads that wait. Another one follows soon.
const PROGRESS_ROOM: usize = 16;
/// The preference with the name of this device.
const NAME: &str = "device-name";

/// Something that another device changed here.
#[derive(Debug)]
pub enum Event {
    /// Its changes arrived.
    Changed(Merged),
    /// These books got a cue sheet.
    Sheets(Vec<BookId>),
    /// The file of a book arrived.
    Arrived(BookId),
    /// The file of a book arrived, and it needs a conversion before the library has the book.
    Original(Original),
}

/// Why something with another device failed, for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trouble {
    /// The device is not on this network, is off, or a firewall closes it.
    Away,
    /// The other device does not trust this one any more.
    Unpaired,
    /// The code is wrong, too old or already used.
    Code,
    /// No device on the network shows the code.
    NotFound,
    /// The text is not a code.
    NotACode,
    /// The times of the devices are too different.
    Time,
    /// The devices have different versions of the app.
    Version,
    /// The other device does not have the book.
    NoBook,
    /// There are too many devices.
    TooMany,
    /// Something else.
    Failed,
}

impl From<&SyncError> for Trouble {
    fn from(error: &SyncError) -> Self {
        match error {
            SyncError::Connection(_) | SyncError::Silence | SyncError::Address => Self::Away,
            SyncError::Refused(Refusal::Unpaired)
            | SyncError::Library(LibraryError::UnknownPeer) => Self::Unpaired,
            SyncError::Refused(Refusal::Code) => Self::Code,
            SyncError::Refused(Refusal::Time) | SyncError::Library(LibraryError::FromTheFuture) => {
                Self::Time
            }
            SyncError::Refused(Refusal::NoBook) => Self::NoBook,
            SyncError::Library(LibraryError::TooManyPeers { .. }) => Self::TooMany,
            SyncError::Version => Self::Version,
            SyncError::NotFound => Self::NotFound,
            SyncError::NotACode => Self::NotACode,
            _ => Self::Failed,
        }
    }
}

/// Another device, for the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    /// The device.
    pub id: DeviceId,
    /// Its name.
    pub name: String,
    /// When both had the same data, in milliseconds since 1970.
    pub synced: Option<u64>,
    /// Whether both exchange data now.
    pub is_working: bool,
    /// Why the last exchange failed.
    pub trouble: Option<Trouble>,
}

/// The code that this device shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Invitation {
    /// The code.
    pub code: Shown,
    /// Where this device listens, for a network that does not let devices find each other.
    pub addresses: Vec<SocketAddr>,
    /// When it stops working, in milliseconds since 1970.
    pub ends: u64,
    /// The command that opens the firewall, if this system needs one.
    pub firewall: Option<String>,
}

/// What came of the code of another device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state", content = "trouble")]
pub enum Pairing {
    /// Nothing happens.
    #[default]
    None,
    /// This device looks for the one with the code.
    Searching,
    /// It failed.
    Failed(Trouble),
}

/// A book that comes from another device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Download {
    /// The bytes that are here.
    pub here: u64,
    /// The size of the file. It is 0 until the other device answers.
    pub bytes: u64,
    /// Why it stopped.
    pub trouble: Option<Trouble>,
}

/// What the person sees about their devices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct View {
    /// The name of this device.
    pub name: String,
    /// The other devices.
    pub devices: Vec<Device>,
    /// The code that this device shows.
    pub invitation: Option<Invitation>,
    /// What came of the code of another device.
    pub pairing: Pairing,
    /// The books that are coming, and those that failed.
    pub downloads: BTreeMap<BookId, Download>,
    /// Whether nothing works with other devices until the app starts again.
    pub is_off: bool,
    /// Whether this device cannot listen, so the others cannot call it.
    pub is_deaf: bool,
    /// Why the last thing that the person asked for failed here.
    pub trouble: Option<Trouble>,
}

/// How the service works.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The port where this device listens. Another one is used when it is taken.
    pub port: u16,
    /// The devices that it talks to.
    pub network: Network,
    /// How long the changes of the person wait for more before they travel.
    pub calm: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            port: PORT,
            network: Network::Local,
            calm: CALM,
        }
    }
}

enum Command {
    Invite,
    StopInviting,
    Pair(Result<Code, SyncError>, Option<SocketAddr>),
    Remove(DeviceId),
    Rename(String),
    Fetch(BookId),
    StopFetching(BookId),
    Look,
    /// Open a connection to play there.
    Call {
        device: DeviceId,
        is_first: bool,
        answer: oneshot::Sender<Result<Box<Channel>, SyncError>>,
    },
    /// Exchange with one device now.
    Exchange(DeviceId),
}

/// Something for the owner of the music.
pub(crate) enum Call {
    /// A device wants to play here.
    Visit(DeviceId, Box<Channel>),
    /// The person does not trust a device any more.
    Removed(DeviceId),
    /// The changes of another device arrived.
    Changed(Merged),
}

/// What the other devices want from the music of this one. [`Stage`](crate::Stage) takes it.
pub struct Calls(mpsc::UnboundedReceiver<Call>);

impl Calls {
    pub(crate) async fn next(&mut self) -> Option<Call> {
        self.0.recv().await
    }
}

/// The work with the other devices of the person. It ends when this is dropped.
#[derive(Clone)]
pub struct Devices {
    commands: mpsc::UnboundedSender<Command>,
    view: watch::Receiver<View>,
}

impl Devices {
    /// Starts the work. `name` is the name of this device until the person gives it another one.
    ///
    /// # Errors
    ///
    /// The library fails, or the key of this device cannot be read or made.
    pub async fn start(
        library: Library,
        key: &Path,
        name: &str,
        options: Options,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Event>, Calls), SyncError> {
        let name = match library.preference(NAME).await? {
            Some(name) => name,
            None => device_name(name),
        };
        let local = Local {
            identity: Arc::new(Identity::open(key)?),
            name,
            port: 0,
            network: options.network,
            library,
        };
        let (commands, received) = mpsc::unbounded_channel();
        let (tell, events) = mpsc::unbounded_channel();
        let (calls, called) = mpsc::unbounded_channel();
        let (progress, moved) = mpsc::channel(PROGRESS_ROOM);
        let (view, seen) = watch::channel(View::default());
        let mut service = Service {
            port: options.port,
            calm: options.calm,
            revision: local.library.revision(),
            local,
            listener: None,
            discovery: None,
            found: watch::channel(Found::new()).1,
            tried: BTreeSet::new(),
            invitations: Arc::default(),
            links: BTreeMap::new(),
            jobs: JoinSet::new(),
            work: BTreeMap::new(),
            downloads: BTreeMap::new(),
            queue: Arc::default(),
            progress,
            state: View::default(),
            view,
            events: tell,
            calls,
        };
        service.load_peers().await?;
        service.adjust().await;
        service.publish();
        tokio::spawn(service.run(received, moved));
        let devices = Self {
            commands,
            view: seen,
        };
        Ok((devices, events, Calls(called)))
    }

    /// A device alone, for when the work cannot start. Reading and music do not need it.
    #[must_use]
    pub fn off(name: &str) -> (Self, mpsc::UnboundedReceiver<Event>, Calls) {
        let view = View {
            name: device_name(name),
            is_off: true,
            ..View::default()
        };
        // Nobody holds the other ends, so every command and every wait ends at once.
        let devices = Self {
            commands: mpsc::unbounded_channel().0,
            view: watch::channel(view).1,
        };
        (
            devices,
            mpsc::unbounded_channel().1,
            Calls(mpsc::unbounded_channel().1),
        )
    }

    /// What the person sees now and later.
    pub fn view(&self) -> watch::Receiver<View> {
        self.view.clone()
    }

    /// Shows a new code to pair another device.
    pub fn invite(&self) {
        self.tell(Command::Invite);
    }

    /// Hides the code, which then stops working.
    pub fn stop_inviting(&self) {
        self.tell(Command::StopInviting);
    }

    /// Pairs with the device that shows a code. The address helps when the network does not let
    /// devices find each other.
    pub fn pair(&self, code: &str, address: Option<SocketAddr>) {
        self.tell(Command::Pair(Code::read(code), address));
    }

    /// Stops trusting a device.
    pub fn remove(&self, device: DeviceId) {
        self.tell(Command::Remove(device));
    }

    /// Gives this device another name.
    pub fn rename(&self, name: &str) {
        self.tell(Command::Rename(device_name(name)));
    }

    /// Brings the file of a book from another device.
    pub fn fetch(&self, book: BookId) {
        self.tell(Command::Fetch(book));
    }

    /// Stops bringing a book. What is here stays for the next time.
    pub fn stop_fetching(&self, book: BookId) {
        self.tell(Command::StopFetching(book));
    }

    /// Looks for the other devices again, because the person came back to the app.
    pub fn look(&self) {
        self.tell(Command::Look);
    }

    /// Exchanges with one device now, because the person waits for the result.
    pub(crate) fn exchange(&self, device: DeviceId) {
        self.tell(Command::Exchange(device));
    }

    /// Opens a connection to play on another device. A first one brings the changes of the person
    /// before, so that the music there knows them.
    pub(crate) async fn call(
        &self,
        device: DeviceId,
        is_first: bool,
    ) -> Result<Box<Channel>, SyncError> {
        let (answer, channel) = oneshot::channel();
        self.tell(Command::Call {
            device,
            is_first,
            answer,
        });
        channel.await.map_err(|_| SyncError::Silence)?
    }

    fn tell(&self, command: Command) {
        // The service ends only with the app.
        let _ = self.commands.send(command);
    }
}

/// What this device knows about a peer.
struct Link {
    peer: Peer,
    /// The revision of this device up to which the peer knows everything, since the start.
    known: Option<u64>,
    is_working: bool,
    /// The person waits for an exchange that did not start yet.
    is_urgent: bool,
    trouble: Option<Trouble>,
    failures: u32,
    /// When to call it.
    due: Option<Instant>,
    /// Before this moment, only a sign of the peer or the person makes this device call it.
    rests_until: Option<Instant>,
}

impl Link {
    fn new(peer: Peer) -> Self {
        Self {
            peer,
            known: None,
            is_working: false,
            is_urgent: false,
            trouble: None,
            failures: 0,
            due: Some(Instant::now()),
            rests_until: None,
        }
    }

    /// Plans a call after a change here.
    fn plan(&mut self, revision: u64, calm: Duration) {
        if self.due.is_none() && self.known.is_none_or(|known| known < revision) {
            let calm = Instant::now() + calm;
            self.due = Some(self.rests_until.map_or(calm, |rest| rest.max(calm)));
        }
    }
}

/// How an exchange ended.
struct Outcome {
    device: DeviceId,
    exchanged: Exchanged,
    result: Result<(), SyncError>,
}

/// What a device that called got.
enum Visited {
    Paired(DeviceId),
    Exchanged(Outcome),
    Book,
    Play(DeviceId, Box<Channel>),
}

/// What a job did.
enum Finished {
    Exchanged(Outcome),
    /// This device called an address to see who is there, or a device to play there.
    Called(Option<Outcome>),
    /// A device called.
    Visited(Result<Visited, SyncError>),
    Paired(Result<DeviceId, SyncError>),
    Fetched(BookId, Result<Stored, SyncError>),
}

/// What a job works on, to know what ended when it gives no result.
enum Job {
    Exchange(DeviceId),
    Visit,
    Probe,
    Pair,
    Fetch(BookId),
    Call,
}

struct Progress {
    book: BookId,
    here: u64,
    bytes: u64,
}

struct Service {
    port: u16,
    calm: Duration,
    local: Local,
    revision: watch::Receiver<u64>,
    listener: Option<TcpListener>,
    discovery: Option<Discovery>,
    found: watch::Receiver<Found>,
    /// The found addresses that this device called already.
    tried: BTreeSet<SocketAddr>,
    invitations: Arc<Invitations>,
    links: BTreeMap<DeviceId, Link>,
    jobs: JoinSet<Finished>,
    /// What each job works on.
    work: BTreeMap<Id, Job>,
    downloads: BTreeMap<BookId, AbortHandle>,
    /// Lets one book come at a time.
    queue: Arc<Mutex<()>>,
    progress: mpsc::Sender<Progress>,
    state: View,
    view: watch::Sender<View>,
    events: mpsc::UnboundedSender<Event>,
    calls: mpsc::UnboundedSender<Call>,
}

impl Service {
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Command>,
        mut moved: mpsc::Receiver<Progress>,
    ) {
        loop {
            let wake = self.wake();
            let result = tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.follow(command).await,
                    None => return,
                },
                stream = accept(self.listener.as_ref()) => {
                    self.welcome(stream);
                    Ok(())
                }
                Some(finished) = self.jobs.join_next_with_id() => match finished {
                    Ok((id, finished)) => {
                        self.end(id, false);
                        self.finish(finished).await
                    }
                    // The person stopped it, or it failed in a way that nobody expected.
                    Err(error) => {
                        self.end(error.id(), true);
                        Ok(())
                    }
                },
                Some(progress) = moved.recv() => {
                    self.move_download(&progress);
                    Ok(())
                }
                Ok(()) = self.revision.changed() => {
                    self.plan();
                    Ok(())
                }
                Ok(()) = self.found.changed() => {
                    self.probe();
                    Ok(())
                }
                () = sleep_until(wake.unwrap_or_else(Instant::now)), if wake.is_some() => Ok(()),
            };
            if let Err(error) = result {
                self.state.trouble = Some(Trouble::from(&error));
            }
            self.exchange_when_due();
            self.adjust().await;
            self.publish();
        }
    }

    /// When something happens without a message.
    fn wake(&self) -> Option<Instant> {
        let calls = self.links.values().filter(|link| !link.is_working);
        calls
            .filter_map(|link| link.due)
            .chain(self.invitations.until())
            .min()
    }

    async fn follow(&mut self, command: Command) -> Result<(), SyncError> {
        self.state.trouble = None;
        match command {
            Command::Invite => self.invite().await,
            Command::StopInviting => {
                self.invitations.close();
                Ok(())
            }
            Command::Pair(Ok(code), address) => {
                self.listen().await;
                self.state.pairing = Pairing::Searching;
                let (local, found) = (self.local.clone(), self.found.clone());
                self.start(Job::Pair, async move {
                    Finished::Paired(find_and_pair(&local, &code, address, found).await)
                });
                Ok(())
            }
            Command::Pair(Err(error), _) => {
                self.state.pairing = Pairing::Failed(Trouble::from(&error));
                Ok(())
            }
            Command::Remove(device) => {
                // What runs could still give data to the device.
                self.jobs.abort_all();
                let _ = self.calls.send(Call::Removed(device.clone()));
                self.local.library.remove_peer(&device).await?;
                self.load_peers().await?;
                self.look();
                Ok(())
            }
            Command::Rename(name) => {
                if !name.is_empty() {
                    self.local.library.set_preference(NAME, &name).await?;
                    self.local.name = name;
                    self.look();
                }
                Ok(())
            }
            Command::Fetch(book) => {
                self.fetch(book);
                Ok(())
            }
            Command::StopFetching(book) => {
                if let Some(job) = self.downloads.remove(&book) {
                    job.abort();
                }
                self.state.downloads.remove(&book);
                Ok(())
            }
            Command::Look => {
                self.look();
                Ok(())
            }
            Command::Call {
                device,
                is_first,
                answer,
            } => {
                self.call(&device, is_first, answer);
                Ok(())
            }
            Command::Exchange(device) => {
                if let Some(link) = self.links.get_mut(&device) {
                    link.due = Some(Instant::now());
                    link.is_urgent = true;
                }
                Ok(())
            }
        }
    }

    /// Calls every device now.
    fn look(&mut self) {
        for link in self.links.values_mut() {
            link.due = Some(Instant::now());
            link.failures = 0;
        }
    }

    async fn invite(&mut self) -> Result<(), SyncError> {
        self.listen().await;
        let addresses = self.local.network.own_addresses()?;
        let port = self.local.port;
        let sockets: Vec<SocketAddr> = addresses
            .iter()
            .map(|address| SocketAddr::from((address.ip, port)))
            .collect();
        let code = self
            .invitations
            .open(self.local.identity.fingerprint(), &sockets)?;
        self.state.invitation = Some(Invitation {
            code,
            addresses: sockets,
            ends: self.local.library.now() + CODE_LIFE.as_secs() * 1000,
            firewall: firewall_command(port, &addresses),
        });
        Ok(())
    }

    /// Listens only while another device can have a reason to call.
    async fn adjust(&mut self) {
        if self.invitations.until().is_none() {
            self.state.invitation = None;
        }
        let is_needed = !self.links.is_empty()
            || self.state.invitation.is_some()
            || self.state.pairing == Pairing::Searching;
        if is_needed {
            self.listen().await;
        } else {
            self.listener = None;
            self.discovery = None;
            self.local.port = 0;
            self.tried.clear();
        }
    }

    async fn listen(&mut self) {
        if self.listener.is_none() {
            let ip = self.local.network.listens_at();
            let listener = match TcpListener::bind((ip, self.port)).await {
                Ok(listener) => Ok(listener),
                Err(_) => TcpListener::bind((ip, 0)).await,
            };
            let bound = listener.and_then(|listener| Ok((listener.local_addr()?.port(), listener)));
            self.state.is_deaf = bound.is_err();
            if let Ok((port, listener)) = bound {
                self.local.port = port;
                self.listener = Some(listener);
            }
        }
        if self.discovery.is_none()
            && self.listener.is_some()
            && self.local.network == Network::Local
        {
            // Without it, the last addresses and the codes still work.
            if let Ok(discovery) = Discovery::start(self.local.port) {
                self.found = discovery.found();
                self.discovery = Some(discovery);
            }
        }
    }

    fn welcome(&mut self, stream: TcpStream) {
        let is_local = stream
            .peer_addr()
            .is_ok_and(|address| self.local.network.allows(address.ip()));
        if !is_local || self.count(|job| matches!(job, Job::Visit)) >= MOST_VISITS {
            return;
        }
        let (local, invitations) = (self.local.clone(), self.invitations.clone());
        self.start(Job::Visit, async move {
            Finished::Visited(visit(&local, stream, &invitations).await)
        });
    }

    fn plan(&mut self) {
        let revision = *self.revision.borrow_and_update();
        for link in self.links.values_mut() {
            link.plan(revision, self.calm);
        }
    }

    fn exchange_when_due(&mut self) {
        let now = Instant::now();
        let found = addresses(&self.found.borrow());
        let mut called = Vec::new();
        for link in self.links.values_mut() {
            if link.is_working || link.due.is_none_or(|due| due > now) {
                continue;
            }
            link.due = None;
            link.is_working = true;
            link.is_urgent = false;
            called.push(link.peer.clone());
        }
        for peer in called {
            let (local, found) = (self.local.clone(), found.clone());
            self.start(Job::Exchange(peer.device.clone()), async move {
                Finished::Exchanged(call_to_exchange(&local, &peer, &found).await)
            });
        }
    }

    /// Calls the addresses that are new on the network. One of them can be a device of the person
    /// that changed its address or just started. The others wait until a call ends.
    fn probe(&mut self) {
        let found = addresses(&self.found.borrow_and_update());
        self.tried.retain(|address| found.contains(address));
        if self.links.is_empty() {
            return;
        }
        let peers: Vec<Peer> = self.links.values().map(|link| link.peer.clone()).collect();
        let running = self.count(|job| matches!(job, Job::Probe));
        let new: Vec<SocketAddr> = found
            .into_iter()
            .filter(|address| !self.tried.contains(address))
            .take(MOST_PROBES.saturating_sub(running))
            .collect();
        for address in new {
            self.tried.insert(address);
            let (local, peers) = (self.local.clone(), peers.clone());
            self.start(Job::Probe, async move {
                // Somebody else can use the app on the same network.
                let Ok((peer, mut channel)) = local.call(address, &peers, Purpose::Exchange).await
                else {
                    return Finished::Called(None);
                };
                let mut exchanged = Exchanged::default();
                let turn = Turn::Caller;
                let result =
                    exchange(&local.library, &peer, &mut channel, turn, &mut exchanged).await;
                Finished::Called(Some(Outcome {
                    device: peer.device,
                    exchanged,
                    result,
                }))
            });
        }
    }

    fn fetch(&mut self, book: BookId) {
        if self.downloads.contains_key(&book) {
            return;
        }
        self.state
            .downloads
            .insert(book.clone(), Download::default());
        let peers: Vec<Peer> = self.links.values().map(|link| link.peer.clone()).collect();
        let found = addresses(&self.found.borrow());
        let (local, progress) = (self.local.clone(), self.progress.clone());
        let (queue, wanted) = (self.queue.clone(), book.clone());
        let job = self.start(Job::Fetch(book.clone()), async move {
            let _turn = queue.lock().await;
            let result = fetch_book(&local, &peers, &found, &wanted, &progress).await;
            Finished::Fetched(wanted, result)
        });
        self.downloads.insert(book, job);
    }

    /// Opens a connection for the music. A device that is away does not get a second call.
    fn call(
        &mut self,
        device: &DeviceId,
        is_first: bool,
        answer: oneshot::Sender<Result<Box<Channel>, SyncError>>,
    ) {
        let Some(link) = self.links.get(device) else {
            // The one who asked can be gone.
            let _ = answer.send(Err(SyncError::Refused(Refusal::Unpaired)));
            return;
        };
        let (local, peer) = (self.local.clone(), link.peer.clone());
        let found = addresses(&self.found.borrow());
        self.start(Job::Call, async move {
            let mut outcome = None;
            if is_first {
                let exchanged = call_to_exchange(&local, &peer, &found).await;
                if let Err(error) = &exchanged.result
                    && Trouble::from(error) == Trouble::Away
                {
                    let _ = answer.send(Err(SyncError::Silence));
                    return Finished::Called(Some(exchanged));
                }
                outcome = Some(exchanged);
            }
            let channel = reach(&local, &peer, &found, &Purpose::Play).await;
            let _ = answer.send(channel.map(|(_, channel)| Box::new(channel)));
            Finished::Called(outcome)
        });
    }

    fn move_download(&mut self, progress: &Progress) {
        if self.downloads.contains_key(&progress.book)
            && let Some(download) = self.state.downloads.get_mut(&progress.book)
        {
            download.here = progress.here;
            download.bytes = progress.bytes;
        }
    }

    async fn finish(&mut self, finished: Finished) -> Result<(), SyncError> {
        match finished {
            Finished::Exchanged(outcome) => {
                if let Some(link) = self.links.get_mut(&outcome.device) {
                    link.is_working = false;
                }
                self.note(outcome).await?;
            }
            Finished::Called(None) => {}
            Finished::Called(Some(outcome)) => self.note(outcome).await?,
            Finished::Visited(visit) => {
                match visit {
                    Ok(Visited::Exchanged(outcome)) => self.note(outcome).await?,
                    Ok(Visited::Paired(device)) => self.meet(&device).await?,
                    // The person can remove a device while it calls.
                    Ok(Visited::Play(device, channel)) if self.links.contains_key(&device) => {
                        // Without an owner of the music the connection ends, and the caller sees it.
                        let _ = self.calls.send(Call::Visit(device, channel));
                    }
                    // Whoever called sees the reason of an error.
                    Ok(Visited::Book | Visited::Play(..)) | Err(_) => {}
                }
            }
            Finished::Paired(Ok(device)) => {
                self.state.pairing = Pairing::None;
                self.meet(&device).await?;
            }
            Finished::Paired(Err(error)) => {
                self.state.pairing = Pairing::Failed(Trouble::from(&error));
            }
            Finished::Fetched(book, result) => {
                self.downloads.remove(&book);
                match result {
                    Ok(stored) => {
                        self.state.downloads.remove(&book);
                        let _ = self.events.send(match stored {
                            Stored::Added(added) => Event::Arrived(added.book),
                            Stored::Original(original) => Event::Original(original),
                        });
                    }
                    Err(error) => {
                        let download = self.state.downloads.entry(book).or_default();
                        download.trouble = Some(Trouble::from(&error));
                    }
                }
            }
        }
        Ok(())
    }

    /// Remembers how an exchange ended, whoever started it.
    async fn note(&mut self, outcome: Outcome) -> Result<(), SyncError> {
        let Outcome {
            device,
            exchanged,
            result,
        } = outcome;
        if !exchanged.merged.is_empty() {
            let _ = self.calls.send(Call::Changed(exchanged.merged.clone()));
            let _ = self.events.send(Event::Changed(exchanged.merged));
        }
        if !exchanged.sheets.is_empty() {
            let _ = self.events.send(Event::Sheets(exchanged.sheets));
        }
        self.load_peers().await?;
        let revision = *self.revision.borrow();
        if let Some(link) = self.links.get_mut(&device) {
            match &result {
                Ok(()) => {
                    link.known = exchanged.known;
                    link.trouble = None;
                    link.failures = 0;
                    link.rests_until = None;
                    link.due = None;
                    link.plan(revision, self.calm);
                    if link.is_urgent {
                        link.due = Some(Instant::now());
                    }
                }
                Err(error) => {
                    link.trouble = Some(Trouble::from(error));
                    let pause = FIRST_PAUSE * 2_u32.pow(link.failures.min(MOST_DOUBLES));
                    link.failures += 1;
                    let rest = Instant::now() + pause;
                    link.rests_until = Some(rest);
                    // A connection can end by accident, but an absent device gives a sign when it
                    // comes back.
                    link.due = (link.failures <= MOST_RETRIES).then_some(rest);
                }
            }
        }
        Ok(())
    }

    /// Starts to work with a device after the pairing. It can be an old one that forgot this one.
    async fn meet(&mut self, device: &DeviceId) -> Result<(), SyncError> {
        self.links.remove(device);
        self.load_peers().await
    }

    /// Reads the devices again. A new one gets a call at once.
    async fn load_peers(&mut self) -> Result<(), SyncError> {
        let mut before = std::mem::take(&mut self.links);
        for peer in self.local.library.peers().await? {
            let link = match before.remove(&peer.device) {
                Some(link) if link.peer.fingerprint == peer.fingerprint => Link { peer, ..link },
                _ => Link::new(peer),
            };
            self.links.insert(link.peer.device.clone(), link);
        }
        Ok(())
    }

    fn start(
        &mut self,
        job: Job,
        work: impl Future<Output = Finished> + Send + 'static,
    ) -> AbortHandle {
        let handle = self.jobs.spawn(work);
        self.work.insert(handle.id(), job);
        handle
    }

    fn count(&self, is_one: impl Fn(&Job) -> bool) -> usize {
        self.work.values().filter(|job| is_one(job)).count()
    }

    /// Forgets a job that ended. One that `is_lost` gave no result, so what waited for it stops.
    fn end(&mut self, id: Id, is_lost: bool) {
        match self.work.remove(&id) {
            Some(Job::Probe) => self.probe(),
            Some(Job::Exchange(device)) if is_lost => {
                if let Some(link) = self.links.get_mut(&device) {
                    link.is_working = false;
                }
            }
            Some(Job::Pair) if is_lost => self.state.pairing = Pairing::None,
            // The person can have asked for the same book again.
            Some(Job::Fetch(book))
                if is_lost && self.downloads.get(&book).is_some_and(|job| job.id() == id) =>
            {
                self.downloads.remove(&book);
                self.state.downloads.remove(&book);
            }
            _ => {}
        }
    }

    fn publish(&mut self) {
        self.state.name.clone_from(&self.local.name);
        self.state.devices = self
            .links
            .values()
            .map(|link| Device {
                id: link.peer.device.clone(),
                name: link.peer.name.clone(),
                synced: link.peer.synced,
                is_working: link.is_working,
                trouble: link.trouble,
            })
            .collect();
        self.state.devices.sort_by(|a, b| a.name.cmp(&b.name));
        self.view.send_if_modified(|view| {
            let is_new = *view != self.state;
            if is_new {
                view.clone_from(&self.state);
            }
            is_new
        });
    }
}

fn addresses(found: &Found) -> Vec<SocketAddr> {
    found.values().flatten().copied().collect()
}

/// The next device that calls. Without a listener it waits for ever.
async fn accept(listener: Option<&TcpListener>) -> TcpStream {
    let Some(listener) = listener else {
        return std::future::pending().await;
    };
    loop {
        match listener.accept().await {
            Ok((stream, _)) => return stream,
            Err(_) => sleep(ACCEPT_PAUSE).await,
        }
    }
}

/// Does what a device that called wants.
async fn visit(
    local: &Local,
    stream: TcpStream,
    invitations: &Invitations,
) -> Result<Visited, SyncError> {
    let (peer, purpose, mut channel) = match local.receive_visit(stream, invitations).await? {
        Visit::Paired(device) => return Ok(Visited::Paired(device)),
        Visit::Asks {
            peer,
            purpose,
            channel,
        } => (peer, purpose, channel),
    };
    match purpose {
        Purpose::Exchange => {
            let mut exchanged = Exchanged::default();
            let turn = Turn::Listener;
            let result = exchange(&local.library, &peer, &mut channel, turn, &mut exchanged).await;
            Ok(Visited::Exchanged(Outcome {
                device: peer.device,
                exchanged,
                result,
            }))
        }
        Purpose::Book { book, from } => {
            send_book(&local.library, &mut channel, &book, from).await?;
            Ok(Visited::Book)
        }
        Purpose::Play => Ok(Visited::Play(peer.device, channel)),
        // A known device pairs through the door, never here.
        Purpose::Pair { .. } => Err(SyncError::Wrong("purpose")),
    }
}

/// Calls a device and exchanges the changes of both.
async fn call_to_exchange(local: &Local, peer: &Peer, found: &[SocketAddr]) -> Outcome {
    let mut exchanged = Exchanged::default();
    let result = async {
        let (peer, mut channel) = reach(local, peer, found, &Purpose::Exchange).await?;
        let turn = Turn::Caller;
        exchange(&local.library, &peer, &mut channel, turn, &mut exchanged).await
    };
    let result = result.await;
    Outcome {
        device: peer.device.clone(),
        exchanged,
        result,
    }
}

/// Calls a device where it was the last time, and then at the addresses that are on the network.
async fn reach(
    local: &Local,
    peer: &Peer,
    found: &[SocketAddr],
    purpose: &Purpose,
) -> Result<(Peer, Channel), SyncError> {
    let last = peer.address.as_ref().and_then(|text| text.parse().ok());
    let others = found
        .iter()
        .copied()
        .filter(|one| Some(*one) != last)
        .take(MOST_TRIES);
    let mut trouble = SyncError::Silence;
    for address in last.into_iter().chain(others) {
        match local
            .call(address, std::slice::from_ref(peer), purpose.clone())
            .await
        {
            Ok(open) => return Ok(open),
            // The address belongs to another device, or to none.
            Err(error) if Trouble::from(&error) == Trouble::Away => {}
            Err(error) => trouble = error,
        }
    }
    Err(trouble)
}

/// Looks for the device that shows a code, first where the code says and then on the network.
async fn find_and_pair(
    local: &Local,
    code: &Code,
    address: Option<SocketAddr>,
    mut found: watch::Receiver<Found>,
) -> Result<DeviceId, SyncError> {
    let mut trouble = SyncError::NotFound;
    let mut tried = BTreeSet::new();
    let mut waiting: Vec<SocketAddr> = address
        .into_iter()
        .chain(code.addresses.iter().copied())
        .collect();
    let search = async {
        loop {
            waiting.extend(addresses(&found.borrow_and_update()));
            for address in std::mem::take(&mut waiting) {
                if !tried.insert(address) {
                    continue;
                }
                match local.pair(address, code).await {
                    Ok(device) => return Some(device),
                    Err(error) if Trouble::from(&error) == Trouble::Away => {}
                    Err(error) => trouble = error,
                }
            }
            if found.changed().await.is_err() {
                return None;
            }
        }
    };
    match timeout(SEARCH, search).await {
        Ok(Some(device)) => Ok(device),
        _ => Err(trouble),
    }
}

/// Brings a book from the first device that has it.
async fn fetch_book(
    local: &Local,
    peers: &[Peer],
    found: &[SocketAddr],
    book: &BookId,
    progress: &mpsc::Sender<Progress>,
) -> Result<Stored, SyncError> {
    let mut trouble = SyncError::Silence;
    for peer in peers {
        let (_, from) = local.library.arriving_file(book)?;
        let purpose = Purpose::Book {
            book: book.clone(),
            from,
        };
        let result = async {
            let (_, mut channel) = reach(local, peer, found, &purpose).await?;
            receive_book(&local.library, &mut channel, book, from, |here, bytes| {
                // When there is no room, the next one says more.
                let _ = progress.try_send(Progress {
                    book: book.clone(),
                    here,
                    bytes,
                });
            })
            .await
        };
        match result.await {
            Ok(stored) => return Ok(stored),
            // Another device can have the book, and its trouble says more than an absent one.
            Err(error) if Trouble::from(&error) == Trouble::Away => {}
            Err(error) => trouble = error,
        }
    }
    Err(trouble)
}

#[cfg(test)]
mod tests;
