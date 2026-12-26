//! Whole devices that talk over the loopback address of this computer.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::io::Write as _;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use readsonance_book::{Limits, Locator};
use readsonance_library::{BookChoice, Fingerprint, MOST_AHEAD, TimeSource};
use readsonance_music::vocabulary::{Style, Tags};
use readsonance_scenes::{CueSheet, method};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;
use crate::tls::{Trusted, connector};
use crate::wire::{LARGE, send, send_bytes};

const START: u64 = 1_800_000_000_000;
/// How long a test waits for something that must happen.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long the changes wait in these tests.
const SHORT_CALM: Duration = Duration::from_millis(200);

#[derive(Clone)]
struct ManualTime(Arc<AtomicU64>);

impl TimeSource for ManualTime {
    fn now(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

struct TestDevice {
    root: PathBuf,
    library: Library,
    time: Arc<AtomicU64>,
    devices: Devices,
    view: watch::Receiver<View>,
    events: mpsc::UnboundedReceiver<Event>,
}

impl Drop for TestDevice {
    fn drop(&mut self) {
        // Windows can hold a file for a moment. The system cleans its temporary folder anyway.
        std::fs::remove_dir_all(&self.root).ok();
    }
}

impl TestDevice {
    async fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "readsonance-sync-{}-{number}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let time = Arc::new(AtomicU64::new(START));
        let library = Library::open(
            &root.join("library"),
            Limits::default(),
            ManualTime(time.clone()),
        )
        .await
        .unwrap();
        let options = Options {
            port: 0,
            network: Network::Loopback(Ipv4Addr::LOCALHOST),
            calm: SHORT_CALM,
        };
        let (devices, events, _calls) =
            Devices::start(library.clone(), &root.join("key"), name, options)
                .await
                .unwrap();
        let view = devices.view();
        Self {
            root,
            library,
            time,
            devices,
            view,
            events,
        }
    }

    /// Waits until the person sees something.
    async fn sees(&mut self, what: impl FnMut(&View) -> bool) -> View {
        timeout(PATIENCE, self.view.wait_for(what))
            .await
            .unwrap()
            .unwrap()
            .clone()
    }

    async fn shows_a_code(&mut self) -> Shown {
        self.devices.invite();
        let view = self.sees(|view| view.invitation.is_some()).await;
        view.invitation.unwrap().code
    }

    /// Pairs both and waits until they have the same.
    async fn pair_with(&mut self, other: &mut Self) {
        let code = other.shows_a_code().await;
        self.devices.pair(&code.link, None);
        self.sees(|view| view.devices.len() == 1).await;
        other.sees(|view| view.devices.len() == 1).await;
        self.agrees_with(other).await;
    }

    /// Waits until both have the same data.
    async fn agrees_with(&self, other: &Self) {
        let agree = async {
            while self.data().await != other.data().await {
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(PATIENCE, agree).await.unwrap();
    }

    /// Everything that travels, in one order.
    async fn data(&self) -> Vec<String> {
        data(&self.library).await
    }

    async fn next_event(&mut self) -> Event {
        timeout(PATIENCE, self.events.recv())
            .await
            .unwrap()
            .unwrap()
    }

    /// Adds a book with a large cover, so that its file has several parts.
    async fn add_book(&self, title: &str) -> BookId {
        let path = self.root.join(format!("{title}.epub"));
        write_book(&path, title);
        self.library.add(&path).await.unwrap().added().unwrap().book
    }

    /// The parts of this device, to say things that the service never says.
    fn local(&self) -> Local {
        Local {
            library: self.library.clone(),
            identity: Arc::new(Identity::open(&self.root.join("key")).unwrap()),
            name: "Raw".to_owned(),
            port: 0,
            network: Network::Loopback(Ipv4Addr::LOCALHOST),
        }
    }

    /// Where it listens.
    async fn address(&mut self) -> SocketAddr {
        let link = self.shows_a_code().await.link;
        let address = Code::read(&link).unwrap().addresses[0];
        self.devices.stop_inviting();
        self.sees(|view| view.invitation.is_none()).await;
        address
    }

    async fn peer(&self) -> Peer {
        self.library.peers().await.unwrap().remove(0)
    }
}

async fn data(library: &Library) -> Vec<String> {
    let mut all = Vec::new();
    let mut since = 0;
    loop {
        let page = library.changes_since(since).await.unwrap();
        all.extend(page.changes.iter().map(|change| format!("{change:?}")));
        if !page.more {
            break;
        }
        since = page.next;
    }
    all.sort();
    all
}

fn write_book(path: &Path, title: &str) {
    let container = r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let package = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:language>en</dc:language></metadata><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#
    );
    let text =
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>1234567890</p></body></html>"#;
    let picture = vec![7; 1_500_000];
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, content) in [
        ("META-INF/container.xml", container.as_bytes()),
        ("book.opf", package.as_bytes()),
        ("a.xhtml", text.as_bytes()),
        ("picture.bin", &picture),
    ] {
        zip.start_file(name, stored).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
}

fn place(offset: u32) -> Locator {
    Locator {
        section: 0,
        offset,
        context: 7,
    }
}

/// An address that leads to another one and closes after some bytes.
async fn cut_after(target: SocketAddr, bytes: u64) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut near, _) = listener.accept().await.unwrap();
        let mut far = TcpStream::connect(target).await.unwrap();
        let (mut from_near, mut to_near) = near.split();
        let (from_far, mut to_far) = far.split();
        let mut from_far = from_far.take(bytes);
        // Whoever ends first closes both.
        tokio::select! {
            _ = tokio::io::copy(&mut from_near, &mut to_far) => {}
            _ = tokio::io::copy(&mut from_far, &mut to_near) => {}
        }
    });
    address
}

#[tokio::test]
async fn devices_pair_with_a_link_and_exchange_what_each_did() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    let book = phone.add_book("Offline").await;
    phone.library.save_position(&book, &place(4)).await.unwrap();
    let other = computer.add_book("Other").await;
    phone.pair_with(&mut computer).await;
    assert_eq!(phone.view.borrow().devices[0].name, "PC");
    assert_eq!(computer.view.borrow().devices[0].name, "Phone");
    let there = computer.library.positions(&book).await.unwrap();
    assert_eq!(there[0].locator, place(4));
    let elsewhere = phone.library.books_elsewhere().await.unwrap();
    assert_eq!(elsewhere[0].id, other);

    // What one does later arrives by itself.
    computer
        .library
        .choose_for_book(&book, &BookChoice::Style(Some(Style::Game)))
        .await
        .unwrap();
    phone.agrees_with(&computer).await;
    let synced = |view: &View| view.devices[0].synced == Some(START) && !view.devices[0].is_working;
    phone.sees(synced).await;
    let mut books = BTreeSet::new();
    while books.len() < 2 {
        if let Event::Changed(merged) = phone.next_event().await {
            books.extend(merged.books);
        }
    }
    assert_eq!(books, [book, other].into());
}

#[tokio::test]
async fn devices_stop_talking_when_both_have_the_same() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.add_book("One").await;
    phone.pair_with(&mut computer).await;
    sleep(SHORT_CALM * 5).await;
    phone.view.borrow_and_update();
    computer.view.borrow_and_update();
    sleep(SHORT_CALM * 5).await;
    assert!(!phone.view.has_changed().unwrap());
    assert!(!computer.view.has_changed().unwrap());
}

#[tokio::test]
async fn a_typed_code_needs_only_an_address() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    let code = computer.shows_a_code().await;
    let address = Code::read(&code.link).unwrap().addresses[0];
    phone.devices.pair(&code.text, Some(address));
    phone.sees(|view| view.devices.len() == 1).await;
    // The code disappears after its use.
    computer
        .sees(|view| view.devices.len() == 1 && view.invitation.is_none())
        .await;
}

#[tokio::test]
async fn a_wrong_code_and_an_old_one_do_not_pair() {
    let mut computer = TestDevice::new("PC").await;
    let mut phone = TestDevice::new("Phone").await;
    let old = computer.shows_a_code().await;
    let address = Code::read(&old.link).unwrap().addresses[0];
    computer.devices.invite();
    computer
        .sees(|view| {
            view.invitation
                .as_ref()
                .is_some_and(|shown| shown.code != old)
        })
        .await;
    phone.devices.pair("not a code", None);
    let failed = |trouble| move |view: &View| view.pairing == Pairing::Failed(trouble);
    phone.sees(failed(Trouble::NotACode)).await;
    phone.devices.pair(&old.text, Some(address));
    phone.sees(failed(Trouble::Code)).await;
    assert!(phone.library.peers().await.unwrap().is_empty());
    assert!(computer.library.peers().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_device_gets_nothing_until_it_pairs_again() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.pair_with(&mut computer).await;
    let device = phone.library.device().clone();
    computer.devices.remove(device);
    computer.sees(|view| view.devices.is_empty()).await;
    let book = computer.add_book("Secret").await;
    phone.add_book("Mine").await;
    phone
        .sees(|view| view.devices[0].trouble.is_some() && !view.devices[0].is_working)
        .await;
    let here = phone.library.books_elsewhere().await.unwrap();
    assert!(here.iter().all(|entry| entry.id != book));

    phone.pair_with(&mut computer).await;
    phone.sees(|view| view.devices[0].trouble.is_none()).await;
}

#[tokio::test]
async fn devices_with_different_times_do_not_mix_their_changes() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.pair_with(&mut computer).await;
    phone.time.store(START + 2 * MOST_AHEAD, Ordering::Relaxed);
    let before = computer.data().await;
    phone.add_book("Future").await;
    phone
        .sees(|view| view.devices[0].trouble == Some(Trouble::Time))
        .await;
    assert_eq!(computer.data().await, before);
}

#[tokio::test]
async fn an_exchange_that_ends_in_the_middle_loses_nothing() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.pair_with(&mut computer).await;
    let address = computer.address().await;
    let local = phone.local();
    for (round, bytes) in (0_u32..).zip([600, 1_500, 2_500, 3_500, 5_000, 8_000, 20_000]) {
        // Many changes that the services do not see until their calm ends.
        for number in 0..30 {
            let book = BookId::try_from(format!("{:064x}", round * 100 + number)).unwrap();
            for library in [&phone.library, &computer.library] {
                library.save_position(&book, &place(number)).await.unwrap();
            }
        }
        let cut = cut_after(address, bytes).await;
        let peer = phone.peer().await;
        let mut exchanged = Exchanged::default();
        if let Ok((peer, mut channel)) = local.call(cut, &[peer], Purpose::Exchange).await {
            let turn = Turn::Caller;
            exchange(&local.library, &peer, &mut channel, turn, &mut exchanged)
                .await
                .ok();
        }
        phone.agrees_with(&computer).await;
    }
}

#[tokio::test]
async fn hostile_visitors_get_nothing_and_stop_nobody() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.add_book("Mine").await;
    phone.pair_with(&mut computer).await;
    let address = computer.address().await;
    let stranger = TestDevice::new("Stranger").await;
    let before = computer.data().await;

    // Somebody that this device does not know.
    let peer = phone.peer().await;
    let answer = stranger
        .local()
        .call(address, &[peer], Purpose::Exchange)
        .await;
    assert!(matches!(answer, Err(SyncError::Refused(Refusal::Unpaired))));
    let (peer, local) = (phone.peer().await, phone.local());
    let wrong = [
        // A message that is longer than any real one.
        [&u32::MAX.to_be_bytes()[..], b"x"].concat(),
        // Something that is not a message.
        [&4_u32.to_be_bytes()[..], b"\xff\xfe{]"].concat(),
        // A device that speaks another version.
        [&14_u32.to_be_bytes()[..], b"{\"protocol\":9}"].concat(),
    ];
    for bytes in &wrong {
        // Before the device knows who calls.
        let own = connector(&local.identity, Trusted::Any).unwrap();
        let stream = TcpStream::connect(address).await.unwrap();
        let name = "device.invalid".try_into().unwrap();
        let mut stream = own.connect(name, stream).await.unwrap();
        stream.write_all(bytes).await.unwrap();
        let mut said = Vec::new();
        timeout(PATIENCE, stream.read_to_end(&mut said))
            .await
            .unwrap()
            .ok();
        // After it.
        let (_, mut channel) = local
            .call(address, std::slice::from_ref(&peer), Purpose::Exchange)
            .await
            .unwrap();
        channel.write_all(bytes).await.unwrap();
        channel.flush().await.unwrap();
        let mut said = Vec::new();
        timeout(PATIENCE, channel.read_to_end(&mut said))
            .await
            .unwrap()
            .ok();
        assert!(said.is_empty());
    }
    // Connections that say nothing.
    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(TcpStream::connect(address).await.unwrap());
    }
    assert_eq!(computer.data().await, before);
    phone.devices.look();
    phone.add_book("Another").await;
    phone.agrees_with(&computer).await;
}

#[tokio::test]
async fn a_cue_sheet_arrives_when_it_fits_the_book() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    phone.pair_with(&mut computer).await;
    // A sheet of the same method, but for a longer book.
    let wrong = r#"{"section":0,"offset":99,"context":0}"#;
    let start = r#"{"section":0,"offset":0,"context":0}"#;
    let tags = serde_json::to_string(&Tags::default()).unwrap();
    let scene = |end: &str| {
        let method = method();
        let text = format!(
            r#"{{"method":{method},"scenes":[{{"start":{start},"end":{end},"words":1,"peak":null,"tags":{tags}}}]}}"#
        );
        serde_json::from_str::<CueSheet>(&text).unwrap()
    };
    let end = r#"{"section":0,"offset":10,"context":0}"#;
    for (title, end, arrives) in [("Good", end, true), ("Bad", wrong, false)] {
        let book = computer.add_book(title).await;
        let sheet = scene(end);
        computer
            .library
            .save_cue_sheet(&book, method(), &sheet)
            .await
            .unwrap();
        phone.add_book(title).await;
        if arrives {
            loop {
                if let Event::Sheets(books) = phone.next_event().await {
                    assert_eq!(books, std::slice::from_ref(&book));
                    break;
                }
            }
        } else {
            // The rest of the exchange still works.
            phone.add_book("Only here").await;
            phone.agrees_with(&computer).await;
            phone.sees(|view| view.devices[0].trouble.is_none()).await;
        }
        let here: Option<CueSheet> = phone.library.cue_sheet(&book, method()).await.unwrap();
        assert_eq!(here, arrives.then_some(sheet));
    }
}

#[tokio::test]
async fn a_book_comes_only_when_the_person_asks() {
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    let book = computer.add_book("Wanted").await;
    phone.pair_with(&mut computer).await;
    assert!(phone.library.books().await.unwrap().is_empty());

    // The first connection ends in the middle, and the second one brings only the rest.
    let address = computer.address().await;
    let cut = cut_after(address, 700_000).await;
    let local = phone.local();
    let purpose = Purpose::Book {
        book: book.clone(),
        from: 0,
    };
    let (_, mut channel) = local
        .call(cut, &[phone.peer().await], purpose)
        .await
        .unwrap();
    let part = receive_book(&phone.library, &mut channel, &book, 0, |_, _| {}).await;
    assert!(part.is_err());
    let (_, here) = phone.library.arriving_file(&book).unwrap();
    assert!(here > 0);

    phone.devices.look();
    phone.sees(|view| !view.devices[0].is_working).await;
    phone.devices.fetch(book.clone());
    loop {
        if let Event::Arrived(arrived) = phone.next_event().await {
            assert_eq!(arrived, book);
            break;
        }
    }
    assert_eq!(phone.library.books().await.unwrap()[0].id, book);
    phone.sees(|view| view.downloads.is_empty()).await;

    let missing = BookId::try_from("a".repeat(64)).unwrap();
    phone.devices.fetch(missing.clone());
    phone
        .sees(|view| {
            view.downloads
                .get(&missing)
                .is_some_and(|one| one.trouble == Some(Trouble::NoBook))
        })
        .await;
}

#[tokio::test]
async fn a_wrong_book_is_not_added() {
    let phone = TestDevice::new("Phone").await;
    let path = phone.root.join("other.epub");
    write_book(&path, "Other");
    let bytes = std::fs::read(&path).unwrap();
    let (mut near, mut far) = tokio::io::duplex(LARGE);
    let book = BookId::try_from("b".repeat(64)).unwrap();
    send(&mut far, &serde_json::json!({ "bytes": bytes.len() }))
        .await
        .unwrap();
    for part in bytes.chunks(200_000) {
        send_bytes(&mut far, part).await.unwrap();
    }
    let result = receive_book(&phone.library, &mut near, &book, 0, |_, _| {}).await;
    assert!(matches!(
        result,
        Err(SyncError::Library(LibraryError::OtherBook))
    ));
    assert!(phone.library.books().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_device_keeps_its_key_and_its_name() {
    let mut phone = TestDevice::new("Phone").await;
    let before: Fingerprint = phone.local().identity.fingerprint().clone();
    phone.devices.rename("  Read\ner ");
    phone.sees(|view| view.name == "Reader").await;
    assert_eq!(*phone.local().identity.fingerprint(), before);
    let options = Options {
        network: Network::Loopback(Ipv4Addr::LOCALHOST),
        ..Options::default()
    };
    let key = phone.root.join("key");
    let (again, _events, _calls) = Devices::start(phone.library.clone(), &key, "Phone", options)
        .await
        .unwrap();
    assert_eq!(again.view().borrow().name, "Reader");
}

/// It uses the real network of this computer, so it runs only by hand.
#[tokio::test]
#[ignore = "needs a local network with multicast"]
async fn devices_find_each_other_on_the_network() {
    let options = Options {
        port: 0,
        network: Network::Local,
        calm: SHORT_CALM,
    };
    let (mut phone, mut computer) = (TestDevice::new("Phone").await, TestDevice::new("PC").await);
    for device in [&mut phone, &mut computer] {
        let (library, key) = (device.library.clone(), device.root.join("key"));
        let started = Devices::start(library, &key, "Real", options).await;
        (device.devices, device.events, _) = started.unwrap();
        device.view = device.devices.view();
    }
    // A typed code says nothing about the address, so the phone must find it.
    let code = computer.shows_a_code().await;
    phone.devices.pair(&code.text, None);
    phone.sees(|view| view.devices.len() == 1).await;
    phone.agrees_with(&computer).await;
    phone.sees(|view| view.devices[0].synced.is_some()).await;
}

#[tokio::test]
async fn a_device_alone_answers_every_command() {
    let (devices, mut events, mut calls) = Devices::off("PC");
    assert!(devices.view().borrow().is_off);
    devices.look();
    devices.invite();
    assert!(events.recv().await.is_none());
    assert!(calls.next().await.is_none());
    let device = DeviceId::try_from("a".repeat(32)).unwrap();
    assert!(devices.call(device, true).await.is_err());
}
