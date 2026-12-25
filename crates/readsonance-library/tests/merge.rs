//! Three devices of one person that change things, meet in any order and must agree at the end.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::collections::BTreeSet;
use std::fs::{copy, create_dir_all, remove_dir_all};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use readsonance_book::{Limits, Locator};
use readsonance_library::{
    BookChoice, BookChoices, BookId, BookTheme, Change, Clock, Correction, DeviceId, Fingerprint,
    Kind, Library, LibraryError, MOST_AHEAD, MOST_THEME_TRACKS, Merged, Page, Position, TimeSource,
    Twin,
};
use readsonance_music::TagCorrection;
use readsonance_music::catalog::{Name, TrackId, VideoId};
use readsonance_music::vocabulary::{Amount, Function, Mood, Style};
use serde_json::{Value, json};

/// The time when a test starts, in milliseconds.
const START: u64 = 1_800_000_000_000;

#[derive(Clone)]
struct ManualTime(Arc<AtomicU64>);

impl TimeSource for ManualTime {
    fn now(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

struct Device {
    root: PathBuf,
    library: Library,
    time: Arc<AtomicU64>,
}

impl Device {
    async fn new(test: &str, name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("merge-{test}-{name}"));
        let _ = remove_dir_all(&root);
        create_dir_all(root.join("music")).unwrap();
        let time = Arc::new(AtomicU64::new(START));
        let library = Library::open(
            &root.join("library"),
            Limits::default(),
            ManualTime(time.clone()),
        )
        .await
        .unwrap();
        Self {
            root,
            library,
            time,
        }
    }

    fn id(&self) -> &DeviceId {
        self.library.device()
    }

    /// Takes everything that another device has and this one did not read.
    async fn read(&self, other: &Self) -> Merged {
        let mut merged = Merged::default();
        loop {
            let peers = self.library.peers().await.unwrap();
            let peer = peers
                .iter()
                .find(|peer| peer.device == *other.id())
                .unwrap();
            let page = other.library.changes_since(peer.cursor).await.unwrap();
            let more = page.more;
            merged.add(self.library.merge(other.id(), page).await.unwrap());
            if !more {
                return merged;
            }
        }
    }

    /// Everything that the app reads from what travels.
    async fn sees(&self) -> Seen {
        let mut books = Vec::new();
        for number in 0..BOOKS {
            let book = book(number);
            books.push((
                self.library.book_choices(&book).await.unwrap(),
                self.library.positions(&book).await.unwrap(),
            ));
        }
        let tracks = self.library.track_choices().await.unwrap();
        Seen {
            books,
            tracks: format!("{tracks:?}"),
        }
    }

    /// Adds a sound file and returns the ID of its track here.
    async fn add_music(&self, sound: &str) -> TrackId {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds");
        copy(from.join(sound), self.root.join("music").join(sound)).unwrap();
        let folder = self.root.join("music");
        self.library.add_music_folder(&folder).await.unwrap();
        self.library.scan_music(|_| {}).await.unwrap();
        let tracks = self.library.local_tracks().await.unwrap();
        tracks[0].id.clone()
    }
}

#[derive(Debug, PartialEq)]
struct Seen {
    books: Vec<(BookChoices, Vec<Position>)>,
    tracks: String,
}

const BOOKS: u64 = 2;

fn book(number: u64) -> BookId {
    BookId::try_from(format!("{number:064x}")).unwrap()
}

fn track(number: u64) -> TrackId {
    TrackId::try_from(format!("track{number:07}")).unwrap()
}

fn place(offset: u32) -> Locator {
    Locator {
        section: 1,
        offset,
        context: offset,
    }
}

/// Small random numbers that a failure can repeat.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        // The generator of Knuth and Lewis. Only its high bits are good.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }

    fn offset(&mut self) -> u32 {
        u32::try_from(self.below(30)).unwrap() * 10
    }
}

async fn trust_each_other(devices: &[Device]) {
    for (number, device) in devices.iter().enumerate() {
        for (other_number, other) in devices.iter().enumerate() {
            if number != other_number {
                let fingerprint = Fingerprint::try_from(format!("{other_number:064x}")).unwrap();
                let library = &device.library;
                library
                    .add_peer(other.id(), "A device", &fingerprint)
                    .await
                    .unwrap();
            }
        }
    }
}

/// One thing that a person does.
async fn act(library: &Library, random: &mut Random) {
    let book = book(random.below(BOOKS));
    let some_track = (random.below(3) > 0).then(|| track(random.below(5)));
    let scene = random.below(3) * 100;
    let (start, end) = (
        place(u32::try_from(scene).unwrap()),
        place(u32::try_from(scene + 100).unwrap()),
    );
    let inside = place(start.offset + random.offset() % 100);
    let choice = match random.below(13) {
        0 => BookChoice::Style((random.below(2) == 0).then_some(Style::Anime)),
        1 => BookChoice::Lyrics(random.below(2) == 0),
        2 => BookChoice::Lock(some_track),
        3 | 4 => BookChoice::SceneLock {
            start,
            end,
            place: inside,
            track: some_track,
        },
        5 => BookChoice::SceneTags {
            start,
            end,
            place: inside,
            correction: TagCorrection::Mood((random.below(2) == 0).then(|| Mood::clamped(0.3))),
        },
        6 => BookChoice::Theme {
            place: place(random.offset()),
            theme: match random.below(3) {
                0 => BookTheme::Automatic,
                1 => BookTheme::Off,
                _ => BookTheme::Tracks(vec![track(random.below(5))]),
            },
        },
        7 => BookChoice::Join {
            one: place(random.offset()),
            other: place(random.offset()),
        },
        8 => BookChoice::Separate {
            place: place(random.offset()),
        },
        9 => {
            let place = place(random.offset());
            return library.save_position(&book, &place).await.unwrap();
        }
        10 => return library.remove(&book).await.unwrap(),
        11 => {
            let tracks = [track(random.below(5))];
            let place = place(random.offset());
            return library.keep_theme(&book, &place, &tracks).await.unwrap();
        }
        _ => {
            let correction = match random.below(3) {
                0 => Correction::Blocked(random.below(2) == 0),
                1 => Correction::Energy(Some(Amount::clamped(0.7))),
                _ => Correction::Functions((random.below(2) == 0).then(BTreeSet::new)),
            };
            let tracks = [track(random.below(5))];
            return library
                .correct_tracks(&tracks, &[correction])
                .await
                .unwrap();
        }
    };
    library.choose_for_book(&book, &choice).await.unwrap();
}

#[tokio::test]
async fn devices_that_meet_in_any_order_agree() {
    for seed in 0..8 {
        let mut random = Random(seed);
        let mut devices = Vec::new();
        for name in ["one", "two", "three"] {
            devices.push(Device::new("order", name).await);
        }
        trust_each_other(&devices).await;
        for _ in 0..90 {
            let one = usize::try_from(random.below(3)).unwrap();
            let other = (one + 1 + usize::try_from(random.below(2)).unwrap()) % 3;
            // The clocks of the devices are not equal, and sometimes no time passes.
            devices[one]
                .time
                .fetch_add(random.below(3) * 700, Ordering::Relaxed);
            if random.below(8) == 0 {
                devices[one].read(&devices[other]).await;
            } else {
                act(&devices[one].library, &mut random).await;
            }
        }
        // No device talks directly with every other one: the middle one carries the changes.
        for (one, other) in [(1, 0), (1, 2), (0, 1), (2, 1)] {
            devices[one].read(&devices[other]).await;
        }
        let seen = devices[0].sees().await;
        assert_eq!(seen, devices[1].sees().await, "seed {seed}");
        assert_eq!(seen, devices[2].sees().await, "seed {seed}");

        // The same messages again change nothing.
        for (one, other) in [(0, 2), (2, 0), (1, 0), (0, 1), (1, 2)] {
            let merged = devices[one].read(&devices[other]).await;
            assert_eq!(merged, Merged::default(), "seed {seed}");
        }
        for device in &devices {
            assert_eq!(seen, device.sees().await, "seed {seed}");
            device.library.close().await;
        }
    }
}

#[tokio::test]
async fn an_older_message_that_comes_late_changes_nothing() {
    let (one, two) = (
        Device::new("late", "one").await,
        Device::new("late", "two").await,
    );
    let devices = [one, two];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let choose = async |style| {
        let choice = BookChoice::Style(Some(style));
        one.library
            .choose_for_book(&book(0), &choice)
            .await
            .unwrap();
        one.library.changes_since(0).await.unwrap()
    };
    let old = choose(Style::Anime).await;
    let new = choose(Style::Game).await;
    let merged = two.library.merge(one.id(), new).await.unwrap();
    assert_eq!(merged.books, BTreeSet::from([book(0)]));
    let merged = two.library.merge(one.id(), old).await.unwrap();
    assert_eq!(merged, Merged::default());
    let choices = two.library.book_choices(&book(0)).await.unwrap();
    assert_eq!(choices.style, Some(Style::Game));
}

#[tokio::test]
async fn a_long_history_comes_in_pages() {
    let devices = [
        Device::new("pages", "one").await,
        Device::new("pages", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let tracks: Vec<TrackId> = (0..1_300).map(track).collect();
    let blocked = [Correction::Blocked(true)];
    one.library.correct_tracks(&tracks, &blocked).await.unwrap();
    let page = one.library.changes_since(0).await.unwrap();
    assert!(page.more && page.changes.len() == 1_000);
    two.read(one).await;
    assert_eq!(two.library.track_choices().await.unwrap().len(), 1_300);

    // A device that lost its data has fewer revisions than the other one read.
    let everything = one.library.changes_since(1_000_000).await.unwrap();
    assert_eq!(everything, page);
}

#[tokio::test]
async fn refuses_what_makes_no_sense() {
    let devices = [
        Device::new("hostile", "one").await,
        Device::new("hostile", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let (book, track) = (book(0), track(0));
    let change = |kind, record: &str, field: &str, value: Value| Change {
        kind,
        record: record.to_owned(),
        field: field.to_owned(),
        value,
        clock: Clock::after(Clock::default(), START),
        device: one.id().clone(),
    };
    let at_place = json!({"section": 1, "offset": 5, "context": 5});
    let long_theme = vec![track.clone(); MOST_THEME_TRACKS + 1];
    let refused = [
        change(Kind::Book, "../../secret", "title", json!("A title")),
        change(Kind::Book, book.as_str(), "unknown", json!(1)),
        change(Kind::Book, book.as_str(), "style", json!("loud")),
        change(Kind::Book, book.as_str(), "forgotten", json!(false)),
        change(
            Kind::Book,
            book.as_str(),
            "title",
            json!("x".repeat(20_000)),
        ),
        change(
            Kind::Book,
            book.as_str(),
            "scene-lock/9/9",
            json!({"place": at_place, "track": track}),
        ),
        change(
            Kind::Book,
            book.as_str(),
            "theme/1/5",
            json!({"place": at_place, "theme": {"tracks": long_theme}}),
        ),
        change(Kind::Position, book.as_str(), "locator", at_place.clone()),
        change(
            Kind::Position,
            &format!("{book}/{}", two.id()),
            "locator",
            at_place.clone(),
        ),
        change(Kind::Track, "NOT A TRACK!", "blocked", json!(true)),
        change(Kind::Track, track.as_str(), "mood", json!("happy")),
        change(Kind::Track, track.as_str(), "seconds", json!(-1)),
        change(Kind::Track, track.as_str(), "video", json!("AAAAAAAAAAA")),
    ];
    let good = change(
        Kind::Book,
        book.as_str(),
        "scene-lock/1/5",
        json!({"place": at_place, "track": track}),
    );
    let page = Page {
        changes: refused.iter().cloned().chain([good.clone()]).collect(),
        next: 14,
        more: false,
    };
    let merged = two.library.merge(one.id(), page.clone()).await.unwrap();
    assert_eq!(merged.refused, refused.len());
    let choices = two.library.book_choices(&book).await.unwrap();
    assert_eq!(choices.scene_locks, [(place(5), track)]);
    assert!(two.library.positions(&book).await.unwrap().is_empty());

    // A page from the future counts neither as stored nor as read.
    let ahead = Change {
        clock: Clock::after(Clock::default(), START + MOST_AHEAD + 1),
        ..good
    };
    let future = Page {
        changes: vec![ahead],
        next: 15,
        more: false,
    };
    let result = two.library.merge(one.id(), future).await;
    assert!(matches!(result, Err(LibraryError::FromTheFuture)));
    assert_eq!(two.library.peers().await.unwrap()[0].cursor, 14);

    two.library.remove_peer(one.id()).await.unwrap();
    let result = two.library.merge(one.id(), page).await;
    assert!(matches!(result, Err(LibraryError::UnknownPeer)));
}

#[tokio::test]
async fn a_device_with_a_wrong_time_recovers() {
    let devices = [
        Device::new("clock", "one").await,
        Device::new("clock", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    one.time.store(START * 2, Ordering::Relaxed);
    for offset in [1, 2] {
        let library = &one.library;
        library
            .save_position(&book(0), &place(offset))
            .await
            .unwrap();
        let choice = BookChoice::Lyrics(offset == 1);
        library.choose_for_book(&book(0), &choice).await.unwrap();
    }
    one.time.store(START, Ordering::Relaxed);
    let page = one.library.changes_since(0).await.unwrap();
    let result = two.library.merge(one.id(), page).await;
    assert!(matches!(result, Err(LibraryError::FromTheFuture)));

    one.library.repair_clock().await.unwrap();
    two.read(one).await;
    assert_eq!(one.sees().await, two.sees().await);
    let positions = two.library.positions(&book(0)).await.unwrap();
    assert_eq!(positions[0].locator, place(2));
    assert_eq!(positions[0].clock.milliseconds(), START);
    let revision = one.library.changes_since(0).await.unwrap().next;
    one.library.repair_clock().await.unwrap();
    assert_eq!(one.library.changes_since(0).await.unwrap().next, revision);
}

#[tokio::test]
async fn the_last_place_on_another_device_is_found_only_when_it_is_new_and_further() {
    let devices = [
        Device::new("elsewhere", "one").await,
        Device::new("elsewhere", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let read = async |device: &Device, minute: u64, offset| {
        device
            .time
            .store(START + minute * 60_000, Ordering::Relaxed);
        let saved = device.library.save_position(&book(0), &place(offset)).await;
        saved.unwrap();
    };
    let elsewhere = async |end: Option<u32>| {
        let end = end.map(place);
        let found = two.library.place_elsewhere(&book(0), end.as_ref()).await;
        found.unwrap().map(|position| position.locator.offset)
    };
    assert_eq!(elsewhere(None).await, None);

    read(one, 1, 50).await;
    two.read(one).await;
    assert_eq!(elsewhere(None).await, Some(50));

    // The person went on here after that.
    read(two, 2, 10).await;
    assert_eq!(elsewhere(Some(12)).await, None);

    read(one, 3, 80).await;
    two.read(one).await;
    assert_eq!(elsewhere(Some(12)).await, Some(80));
    // It is already on the screen, or before it.
    assert_eq!(elsewhere(Some(80)).await, None);
    assert_eq!(elsewhere(Some(90)).await, None);
}

#[tokio::test]
async fn one_recording_is_one_track_on_every_device() {
    let devices = [
        Device::new("tracks", "one").await,
        Device::new("tracks", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let (here, there) = (
        one.add_music("flac.flac").await,
        two.add_music("flac.flac").await,
    );
    assert_ne!(here, there);
    let video = VideoId::try_from("AAAAAAAAAAA".to_owned()).unwrap();
    let title = Name::try_from("A video".to_owned()).unwrap();
    one.library.add_video(&video, &title).await.unwrap();
    one.library.set_twin(&video, Some(&here)).await.unwrap();
    let says = |energy| [Correction::Energy(energy), Correction::Blocked(true)];
    let tracks = [here.clone()];
    let first = says(Some(Amount::clamped(0.2)));
    one.library.correct_tracks(&tracks, &first).await.unwrap();
    let empty = [Correction::Functions(Some(BTreeSet::from([
        Function::Rest,
    ])))];
    one.library.correct_tracks(&tracks, &empty).await.unwrap();

    two.read(one).await;
    assert_eq!(
        two.library.local_tracks().await.unwrap()[0].others,
        std::slice::from_ref(&here)
    );
    assert_eq!(
        two.library.videos().await.unwrap()[0].twin,
        Twin::Track(there.clone())
    );
    let choices = two.library.track_choices().await.unwrap();
    assert_eq!(
        choices[&there].claims.tags.energy,
        Some(Amount::clamped(0.2))
    );
    assert!(choices[&there].blocked && !choices.contains_key(&here));

    // The newer one wins under any ID, also when it takes the choice away.
    two.time.fetch_add(1_000, Ordering::Relaxed);
    let tracks = [there.clone()];
    two.library
        .correct_tracks(&tracks, &says(None))
        .await
        .unwrap();
    one.read(two).await;
    let choices = one.library.track_choices().await.unwrap();
    assert_eq!(choices[&here].claims.tags.energy, None);
    assert_eq!(choices[&here].claims.tags.functions.len(), 1);

    // The older device says the same as before, and now it is the newest.
    one.time.fetch_add(5_000, Ordering::Relaxed);
    let tracks = [here.clone()];
    one.library.correct_tracks(&tracks, &first).await.unwrap();
    two.read(one).await;
    let choices = two.library.track_choices().await.unwrap();
    assert_eq!(
        choices[&there].claims.tags.energy,
        Some(Amount::clamped(0.2))
    );
}

#[tokio::test]
async fn a_chosen_track_without_a_file_here_keeps_its_names() {
    let devices = [
        Device::new("away", "one").await,
        Device::new("away", "two").await,
    ];
    trust_each_other(&devices).await;
    let [one, two] = &devices;
    let track = one.add_music("flac.flac").await;
    assert_eq!(one.library.away_tracks().await.unwrap(), []);
    let known = one.library.local_tracks().await.unwrap().remove(0);
    let block = [Correction::Blocked(true)];
    one.library
        .correct_tracks(std::slice::from_ref(&track), &block)
        .await
        .unwrap();
    assert_eq!(one.library.away_tracks().await.unwrap(), []);

    two.read(one).await;
    let away = two.library.away_tracks().await.unwrap();
    assert_eq!(away.len(), 1);
    assert_eq!((&away[0].id, &away[0].title), (&track, &known.title));
    assert_eq!(
        (&away[0].artist, &away[0].album),
        (&known.artist, &known.album)
    );
    assert!(away[0].files.is_empty());

    // The same recording arrives with an ID of its own.
    two.add_music("flac.flac").await;
    assert_eq!(two.library.away_tracks().await.unwrap(), []);

    // Its file goes away on the first device.
    std::fs::remove_file(one.root.join("music").join("flac.flac")).unwrap();
    one.library.scan_music(|_| {}).await.unwrap();
    let away = one.library.away_tracks().await.unwrap();
    assert_eq!(away[0].id, track);
}
