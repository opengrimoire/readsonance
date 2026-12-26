//! How the reading, the director and two players work together, with a made clock and players that
//! only write down their orders.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_director::{Config, PlayId, Reason, Signal, Source, SourceKind, Status};
use readsonance_library::{
    BookChoices, BookId, BookTheme, LocalTrack, OwnVideo, TrackChoices, Twin,
};
use readsonance_music::TagCorrection;
use readsonance_music::catalog::{CatalogTrack, Name, TrackId, VideoId, read_catalog};
use readsonance_music::vocabulary::{Function, Style};
use readsonance_playback::{
    BookCharacter, BookScenes, CharacterSearch, Conductor, HeardTheme, Input, Kept, Order, Pool,
    ThemeState, View,
};
use readsonance_scenes::{Character, CueSheet, Mention, Role, Scene, Spelling};

const BATTLE: &str =
    r#"{"mood":-0.5,"energy":0.9,"tension":0.9,"functions":{"combat":1,"danger":0.5}}"#;
const REST: &str = r#"{"mood":0.7,"energy":0.1,"tension":0.05,"functions":{"rest":1}}"#;

const SCENE: u32 = 10_000;

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

fn place(offset: u32) -> Locator {
    Locator {
        section: 0,
        offset,
        context: 0,
    }
}

fn book(name: &str) -> BookId {
    format!("{name:0<64}").try_into().unwrap()
}

fn sheet(scenes: &[&str]) -> CueSheet {
    let scenes = (0..)
        .zip(scenes)
        .map(|(number, text)| Scene {
            start: place(number * SCENE),
            end: place((number + 1) * SCENE),
            words: 1800,
            tags: serde_json::from_str(text).unwrap(),
            peak: None,
        })
        .collect();
    CueSheet { method: 1, scenes }
}

/// A catalog track with one video: a quiet one or a wild one.
fn video(name: &str, text: &str) -> (Style, CatalogTrack) {
    video_of("A game", name, text)
}

fn video_of(work: &str, name: &str, text: &str) -> (Style, CatalogTrack) {
    let line = format!(
        r#"{{"id":"{name:0<12}","title":"{name}","artist":"Somebody","work":"{work}","links":[{{"youtube":"{name:0<11}"}}],"claims":{{"assistant":{{"tags":{text},"vocals":"none"}}}}}}"#
    );
    (Style::Game, read_catalog(&line).unwrap().remove(0))
}

/// The local file of a catalog track.
fn file(name: &str, number: i64) -> LocalTrack {
    LocalTrack {
        id: format!("{name:0>12}").try_into().unwrap(),
        others: Vec::new(),
        title: name.to_owned(),
        artist: None,
        album: Some("A game".to_owned()),
        number: None,
        recording: None,
        seconds: Some(200.0),
        files: vec![number],
        words: readsonance_music::guess(name, ["A game"]),
        heard: None,
    }
}

struct Test {
    conductor: Conductor,
    now: Duration,
    orders: Vec<(SourceKind, Order)>,
}

impl Test {
    /// A battle and a rest. The file of the battle is on this computer, and the rest is a video.
    fn new() -> Self {
        let wanted = [SourceKind::Files, SourceKind::Youtube].into();
        let mut test = Self {
            conductor: Conductor::new(Config::default(), 1, BTreeMap::new(), 0.7, wanted),
            now: seconds(100_000),
            orders: Vec::new(),
        };
        let catalog = [video("battle", BATTLE), video("rest", REST)];
        let pool = Pool::new(&catalog, vec![file("battle", 1)], vec![], &BTreeMap::new());
        test.does(Input::Pool(Arc::new(pool)));
        test.does(Input::Available(SourceKind::Files, true));
        test.does(Input::Available(SourceKind::Youtube, true));
        test.opens("a", 2 * SCENE, BookChoices::default());
        test.does(Input::Cues {
            book: book("a"),
            sheet: sheet(&[BATTLE, REST]),
            complete: true,
        });
        test.does(Input::Music(true));
        test
    }

    fn opens(&mut self, name: &str, length: u32, choices: BookChoices) -> &mut Self {
        self.does(Input::Opened {
            book: book(name),
            sections: vec![length],
            choices,
        })
    }

    fn view(&self) -> View {
        self.conductor.view(self.now)
    }

    fn does(&mut self, input: Input) -> &mut Self {
        self.orders = self.conductor.handle(self.now, input);
        self
    }

    fn wait(&mut self, time: u64) -> &mut Self {
        let end = self.now + seconds(time);
        self.orders.clear();
        while let Some(wake) = self.conductor.wake().filter(|wake| *wake <= end) {
            assert!(wake > self.now);
            self.now = wake;
            self.orders.extend(self.conductor.tick(wake));
        }
        self.now = end;
        self
    }

    /// Shows a page, and stops as soon as a player gets something to play.
    fn read(&mut self, start: u32) -> &mut Self {
        self.does(Input::Shown {
            book: book("a"),
            start: place(start),
            end: place(start + 1000),
        });
        for _ in 0..31 {
            self.wait(1);
            if !self.orders.is_empty() {
                break;
            }
        }
        self
    }

    /// The number and the source of the only play of the last step.
    fn play(&self) -> (PlayId, &Source) {
        let mut plays = self.orders.iter().filter_map(|(kind, order)| match order {
            Order::Play(start) => {
                assert_eq!(*kind, start.source.kind());
                Some((start.play, &start.source))
            }
            _ => None,
        });
        let play = plays.next().unwrap();
        assert_eq!(plays.next(), None);
        play
    }

    /// The battle plays from its file for two minutes, and then the video of the rest starts.
    fn from_file_to_video() -> (Self, PlayId, PlayId) {
        let mut test = Self::new();
        let (file, source) = test.read(0).play();
        assert_eq!(source.kind(), SourceKind::Files);
        test.does(Input::Heard(file, Signal::Sounding));
        test.wait(120).read(SCENE);
        let (video, source) = test.play();
        assert_eq!(source.kind(), SourceKind::Youtube);
        assert_eq!(test.orders.len(), 1, "the file still sounds");
        (test, file, video)
    }
}

const STOP_FILE: fn(PlayId) -> (SourceKind, Order) = |play| (SourceKind::Files, Order::Stop(play));

#[test]
fn a_file_sounds_until_the_browser_does() {
    for signal in [Signal::Sounding, Signal::Holding, Signal::Blocked] {
        let (mut test, file, video) = Test::from_file_to_video();
        test.does(Input::Heard(video, signal));
        assert_eq!(test.orders, [STOP_FILE(file)]);
        test.does(Input::Heard(video, signal));
        assert_eq!(test.orders, []);
    }
}

#[test]
fn a_file_never_stays_after_the_director_stopped() {
    let (mut test, file, video) = Test::from_file_to_video();
    test.does(Input::Heard(video, Signal::Taken));
    assert_eq!(test.orders, [STOP_FILE(file)]);
    assert_eq!(test.view().track, None);

    let (mut test, file, video) = Test::from_file_to_video();
    test.does(Input::Pause);
    let pause = (SourceKind::Youtube, Order::Pause(video));
    assert_eq!(test.orders, [STOP_FILE(file), pause]);

    let (mut test, file, _) = Test::from_file_to_video();
    test.does(Input::Available(SourceKind::Youtube, false));
    assert_eq!(test.orders, [STOP_FILE(file)]);

    let (mut test, file, video) = Test::from_file_to_video();
    test.does(Input::Music(false));
    let stop = (SourceKind::Youtube, Order::Stop(video));
    assert_eq!(test.orders, [STOP_FILE(file), stop]);
}

#[test]
fn a_video_stops_at_once_for_a_file() {
    let (mut test, _, video) = Test::from_file_to_video();
    test.does(Input::Heard(video, Signal::Sounding));
    test.wait(400).read(0);
    let (_, source) = test.play();
    assert_eq!(source.kind(), SourceKind::Files);
    assert!(
        test.orders
            .contains(&(SourceKind::Youtube, Order::Stop(video)))
    );
}

#[test]
fn the_other_player_goes_on_when_the_person_refuses_one() {
    let mut test = Test::new();
    let (file, _) = test.read(0).play();
    test.does(Input::Heard(file, Signal::Sounding)).wait(100);
    test.does(Input::Wanted([SourceKind::Youtube].into()));
    let mut orders = std::mem::take(&mut test.orders);
    assert_eq!(orders.remove(0), STOP_FILE(file));
    test.wait(5);
    orders.append(&mut test.orders);
    test.orders = orders;
    assert_eq!(test.play().1.kind(), SourceKind::Youtube);

    test.does(Input::Pause);
    test.does(Input::Wanted(BTreeSet::new()));
    assert!(matches!(test.view().status, Status::Unavailable { .. }));
    test.wait(100);
    assert_eq!(test.orders, []);
}

#[test]
fn a_late_message_about_another_book_changes_nothing() {
    let mut test = Test::new();
    test.opens("b", SCENE, BookChoices::default());
    test.does(Input::Cues {
        book: book("a"),
        sheet: sheet(&[BATTLE]),
        complete: true,
    });
    test.read(0);
    assert_eq!(test.orders, []);
}

#[test]
fn each_book_has_its_own_choices() {
    let id = |name: &str| TrackId::try_from(format!("{name:0<12}")).unwrap();
    let keep = |name: &str| BookChoices {
        lock: Some(id(name)),
        ..BookChoices::default()
    };
    let mut test = Test::new();
    let (first, _) = test.read(0).play();
    test.does(Input::Heard(first, Signal::Sounding));
    test.does(Input::Choices {
        book: book("a"),
        choices: keep("battle"),
    });
    let kept = |test: &Test| test.view().book.unwrap().lock;
    let battle = Kept {
        // The person has the file, and the choice was about the track of the catalog.
        track: kept(&test).unwrap().track,
        title: Some("battle".to_owned()),
        is_here: true,
    };
    assert_eq!(kept(&test), Some(battle));

    // Another book opens while the music of the first one still plays.
    test.opens("b", SCENE, keep("rest"));
    assert_eq!(test.view().book.unwrap().id, book("b"));
    let is_waiting = |test: &Test| matches!(test.view().status, Status::Waiting { .. });
    assert!(is_waiting(&test));
    test.does(Input::Choices {
        book: book("a"),
        choices: keep("battle"),
    });
    assert_eq!(kept(&test).unwrap().track, id("rest"));
    test.does(Input::Shown {
        book: book("b"),
        start: place(0),
        end: place(1000),
    });
    test.wait(5);
    assert_eq!(test.play().1.kind(), SourceKind::Youtube);

    test.does(Input::Closed);
    assert_eq!(test.view().book, None);
}

#[test]
fn the_view_has_the_scene_that_the_person_reads() {
    let id = TrackId::try_from("unknown00000".to_owned()).unwrap();
    let mut test = Test::new();
    test.opens(
        "a",
        2 * SCENE,
        BookChoices {
            scene_locks: vec![(place(SCENE + 9), id.clone())],
            ..BookChoices::default()
        },
    );
    assert_eq!(test.view().book.unwrap().scene, None);
    test.does(Input::Cues {
        book: book("a"),
        sheet: sheet(&[BATTLE, REST]),
        complete: true,
    });
    test.read(0).wait(5);
    let scene = test.view().book.unwrap().scene.unwrap();
    assert_eq!((scene.start, scene.end), (place(0), place(SCENE)));
    assert_eq!(scene.lock, None);
    test.does(Input::Shown {
        book: book("a"),
        start: place(SCENE + 10),
        end: place(SCENE + 1010),
    });
    test.wait(31);
    let scene = test.view().book.unwrap().scene.unwrap();
    assert_eq!(scene.start, place(SCENE));
    // This device does not have the track, but the choice is still there.
    let lock = Kept {
        track: id,
        title: None,
        is_here: false,
    };
    assert_eq!(scene.lock, Some(lock));
}

#[test]
fn a_press_on_play_tries_a_player_that_is_gone() {
    let mut test = Test::new();
    test.does(Input::Available(SourceKind::Files, false));
    test.does(Input::Resume);
    assert_eq!(test.orders, [(SourceKind::Files, Order::Check)]);
}

#[test]
fn the_view_names_the_track_and_the_volume_reaches_both_players() {
    let mut test = Test::new();
    test.read(0);
    let names = test.view().track.unwrap();
    assert_eq!(names.title, "battle");
    assert_eq!(names.artist.as_deref(), Some("Somebody"));
    test.does(Input::Volume(7.0));
    let volume = Order::Volume(1.0);
    assert_eq!(
        test.orders,
        [
            (SourceKind::Files, volume.clone()),
            (SourceKind::Youtube, volume)
        ]
    );
    test.does(Input::Volume(f32::NAN));
    assert!((test.view().volume - 1.0).abs() < f32::EPSILON);
}

fn own_video(twin: Twin) -> OwnVideo {
    let video = VideoId::try_from("rest0000000".to_owned()).unwrap();
    OwnVideo {
        id: TrackId::of_video(&video),
        video,
        title: Name::try_from("Rest".to_owned()).unwrap(),
        twin,
    }
}

/// The music of a person with one file and at most one video. All of it fits a rest.
fn own_pool(video: Option<OwnVideo>) -> Input {
    let claims = format!(r#"{{"tags":{REST},"vocals":"none"}}"#);
    let said = |id: &TrackId| {
        let choice = TrackChoices {
            claims: serde_json::from_str(&claims).unwrap(),
            ..TrackChoices::default()
        };
        (id.clone(), choice)
    };
    let file = file("rest", 1);
    let ids = [Some(&file.id), video.as_ref().map(|video| &video.id)];
    let choices = ids.into_iter().flatten().map(said).collect();
    let pool = Pool::new(&[], vec![file], video.into_iter().collect(), &choices);
    Input::Pool(Arc::new(pool))
}

/// Only the video of the person can play, and it does.
fn play_own_video() -> (Test, PlayId) {
    let mut test = Test::new();
    test.does(Input::Available(SourceKind::Files, false));
    test.does(own_pool(Some(own_video(Twin::Nobody))));
    let (play, source) = test.read(SCENE).play();
    assert_eq!(source.kind(), SourceKind::Youtube);
    test.does(Input::Heard(play, Signal::Sounding));
    (test, play)
}

#[test]
fn a_video_stops_when_the_person_removes_it() {
    let (mut test, play) = play_own_video();
    test.does(own_pool(None));
    let stop = (SourceKind::Youtube, Order::Stop(play));
    assert_eq!(test.orders, [stop]);
    assert_eq!(test.view().track, None);
}

#[test]
fn a_video_goes_on_when_the_person_joins_it_with_a_file() {
    let (mut test, play) = play_own_video();
    let twin = file("rest", 1).id;
    test.does(own_pool(Some(own_video(Twin::Track(twin.clone())))));
    assert_eq!(test.orders, []);
    test.wait(20);
    assert_eq!(test.orders, []);

    // The person sees one track now, and does not want it.
    let blocked = TrackChoices {
        blocked: true,
        ..TrackChoices::default()
    };
    let choices = [(twin.clone(), blocked)].into();
    let videos = vec![own_video(Twin::Track(twin))];
    let pool = Pool::new(&[], vec![file("rest", 1)], videos, &choices);
    test.does(Input::Pool(Arc::new(pool)));
    assert_eq!(test.orders, [(SourceKind::Youtube, Order::Stop(play))]);
}

fn scenes(test: &Test) -> BookScenes {
    test.conductor.scenes(test.now).unwrap().1
}

#[test]
fn a_person_sees_and_corrects_the_scene_they_read() {
    let mut test = Test::new();
    test.read(0);
    let scene = scenes(&test).details(place(500)).unwrap();
    assert_eq!((scene.start, scene.end), (place(0), place(SCENE)));
    assert_eq!(scene.middle, (0, SCENE / 2));
    assert!(scene.is_here && scene.lock.is_none());
    assert_eq!(scene.track.unwrap().title, "battle");
    assert!(!scene.reasons.is_empty());
    assert!(scene.tags.functions.value.contains(&Function::Combat));
    assert!(!scene.tags.functions.chosen);

    // The person says that nobody fights here, and wants another track.
    let calm = TagCorrection::Functions(Some([Function::Rest].into()));
    let rest: TrackId = "rest00000000".to_owned().try_into().unwrap();
    test.does(Input::Choices {
        book: book("a"),
        choices: BookChoices {
            scene_tags: vec![(place(5000), calm)],
            scene_locks: vec![(place(5000), rest.clone())],
            ..BookChoices::default()
        },
    });
    let scene = scenes(&test).details(place(500)).unwrap();
    assert_eq!(scene.tags.functions.value, [Function::Rest].into());
    assert!(scene.tags.functions.chosen && !scene.tags.mood.chosen);
    let kept = Kept {
        track: rest,
        title: Some("rest".to_owned()),
        is_here: true,
    };
    assert_eq!(scene.lock, Some(kept));
}

#[test]
fn a_person_finds_a_track_for_a_scene_by_any_of_its_names() {
    let mut test = Test::new();
    test.read(0);
    let titles = |query: &str| -> Vec<(String, bool)> {
        let tracks = scenes(&test).tracks(place(0), query).unwrap();
        let tracks = tracks.into_iter();
        tracks
            .map(|track| (track.names.title, track.fits))
            .collect()
    };
    let battle = ("battle".to_owned(), true);
    let rest = ("rest".to_owned(), false);
    assert_eq!(titles(""), [battle.clone(), rest.clone()]);
    assert_eq!(titles(" somebody REST "), [rest]);
    assert_eq!(titles("Bat"), [battle]);
    assert_eq!(titles("nothing"), []);
}

#[test]
fn what_comes_later_in_the_book_stays_a_secret() {
    let mut test = Test::new();
    test.read(0);
    let scenes = scenes(&test);
    let later = place(SCENE + 10);
    assert_eq!(scenes.details(later), None);
    assert_eq!(scenes.tracks(later, ""), None);
    let shown = serde_json::to_value(scenes.all()).unwrap();
    assert_eq!(shown["here"], 0);
    let ahead = shown["scenes"][1].as_object().unwrap();
    let told: Vec<&str> = ahead.keys().map(String::as_str).collect();
    assert_eq!(
        told,
        ["energy", "has_music", "is_kept", "mood", "start", "words"]
    );
    assert!(ahead["start"].is_null());
}

#[test]
fn the_revision_says_when_the_scenes_must_be_read_again() {
    let mut test = Test::new();
    let mut last = 0;
    let mut has_new = |test: &Test| {
        let revision = test.view().book.unwrap().revision;
        std::mem::replace(&mut last, revision) != revision
    };
    assert!(has_new(&test));
    test.read(0).does(Input::Volume(0.2)).wait(30);
    assert!(!has_new(&test));
    test.does(Input::Available(SourceKind::Youtube, false));
    assert!(has_new(&test));
    test.does(Input::Cues {
        book: book("a"),
        sheet: sheet(&[BATTLE, REST, REST]),
        complete: true,
    });
    assert!(has_new(&test));
    // This is about another book.
    test.does(Input::Choices {
        book: book("b"),
        choices: BookChoices::default(),
    });
    assert!(!has_new(&test));
}

/// A character with a name in these places, who speaks there.
fn character(name: &str, places: &[u32]) -> Character {
    let mentions: Vec<_> = places
        .iter()
        .map(|offset| Mention {
            section: 0,
            offset: *offset,
            role: Role::Speaks,
        })
        .collect();
    Character {
        spellings: vec![Spelling {
            text: name.to_owned(),
            count: u32::try_from(places.len()).unwrap(),
            first: mentions[0],
        }],
        place: place(places[0]),
        mentions,
        is_joined: false,
    }
}

fn track_id(name: &str) -> TrackId {
    format!("{name:0<12}").try_into().unwrap()
}

/// A battle with Dantès, whom the book also calls Edmond, and then a rest with Haydée.
fn with_characters(name: &str) -> Input {
    Input::Characters {
        book: book(name),
        characters: Some(vec![
            character("Dantès", &[100, 200, 300, 400]),
            character("Edmond", &[150, 250]),
            character("Haydée", &[SCENE + 100]),
        ]),
    }
}

fn names(characters: &[BookCharacter]) -> Vec<&str> {
    let names = characters.iter().map(|character| character.name.as_str());
    names.collect()
}

#[test]
fn a_person_sees_only_the_characters_they_met_and_joins_two_names() {
    let mut test = Test::new();
    test.does(with_characters("b"));
    test.read(0).wait(10);
    assert_eq!(scenes(&test).characters().search, CharacterSearch::Running);
    assert!(scenes(&test).characters().list.is_empty());
    let revision = test.view().book.unwrap().revision;
    test.does(with_characters("a"));
    assert!(test.view().book.unwrap().revision > revision);
    let met = scenes(&test).characters().list;
    assert_eq!(names(&met), ["Dantès", "Edmond"]);
    assert_eq!(met[0].place, place(100));
    assert_eq!(met[0].theme, ThemeState::Automatic);
    assert!(!met[0].is_joined && met[0].more_names.is_empty());

    let joins = vec![(place(100), place(150))];
    let joined = BookChoices {
        joins,
        ..BookChoices::default()
    };
    let choose = |choices| Input::Choices {
        book: book("a"),
        choices,
    };
    test.does(choose(joined));
    let met = scenes(&test).characters().list;
    assert_eq!(names(&met), ["Dantès"]);
    assert_eq!(met[0].more_names, ["Edmond"]);
    assert!(met[0].is_joined);

    test.does(choose(BookChoices::default()));
    assert_eq!(
        names(&scenes(&test).characters().list),
        ["Dantès", "Edmond"]
    );

    assert_eq!(scenes(&test).characters().search, CharacterSearch::Done);
    test.does(Input::Characters {
        book: book("a"),
        characters: None,
    });
    let found = scenes(&test).characters();
    assert_eq!(found.search, CharacterSearch::Failed);
    assert!(found.list.is_empty());
}

/// Two quiet scenes that Haydée leads, with enough music for a theme.
fn with_a_theme() -> Test {
    let mut test = Test::new();
    let mut catalog = Vec::new();
    for (name, count) in [("sea", 4), ("sky", 9), ("road", 9), ("town", 9)] {
        for number in 0..count {
            let track = format!("{name}{number}");
            let work = if name == "sea" { name } else { &track };
            catalog.push(video_of(work, &track, REST));
        }
    }
    let pool = Pool::new(&catalog, vec![], vec![], &BTreeMap::new());
    test.does(Input::Pool(Arc::new(pool)));
    test.does(Input::Cues {
        book: book("a"),
        sheet: sheet(&[REST, REST]),
        complete: true,
    });
    let places = [100, 200, 300, SCENE + 100, SCENE + 200, SCENE + 300];
    test.does(Input::Characters {
        book: book("a"),
        characters: Some(vec![character("Haydée", &places)]),
    });
    test
}

#[test]
fn the_reason_names_the_character_of_the_theme() {
    let mut test = with_a_theme();
    // Another device stored a track that this one does not know.
    let tracks = vec![track_id("town1"), track_id("gone")];
    test.does(Input::Choices {
        book: book("a"),
        choices: BookChoices {
            themes: vec![(place(200), BookTheme::Tracks(tracks))],
            ..BookChoices::default()
        },
    });
    let mut page = 0;
    test.read(page);
    // Other music comes first, because a theme is a small part of all of it.
    while test.view().theme.is_none() {
        page += 200;
        assert!(page < SCENE);
        let (play, _) = test.play();
        test.does(Input::Heard(play, Signal::Sounding)).wait(100);
        test.does(Input::Shown {
            book: book("a"),
            start: place(page),
            end: place(page + 1000),
        });
        test.wait(80).does(Input::Heard(play, Signal::Ended));
    }
    assert_eq!(test.view().theme.as_deref(), Some("Haydée"));
    // Another device finds the name with the place alone.
    let there = test.view().theme_place.unwrap();
    assert_eq!((there.section, there.offset), (0, 100));
    assert_eq!(test.conductor.name_at(&there, test.now), Some("Haydée"));
    assert_eq!(test.conductor.name_at(&place(SCENE), test.now), None);
    assert_eq!(test.view().track.unwrap().title, "town1");
    let scene = scenes(&test).details(place(500)).unwrap();
    assert_eq!(scene.theme.as_deref(), Some("Haydée"));

    let met = scenes(&test).characters().list;
    assert_eq!(met[0].theme, ThemeState::Chosen);
    let [town, gone] = &met[0].tracks[..] else {
        panic!("two tracks");
    };
    assert_eq!(town.names.as_ref().unwrap().title, "town1");
    assert!(town.can_play && town.version.is_some());
    assert_eq!(gone.id, track_id("gone"));
    assert!(!gone.can_play && gone.names.is_none());

    // The person can find the unknown track to remove it.
    let tracks = scenes(&test).theme_tracks(place(100), "").unwrap();
    assert_eq!(tracks[0].id, track_id("gone"));
    let tracks = scenes(&test).theme_tracks(place(100), "gone").unwrap();
    assert!(tracks.is_empty());

    let find = |query| {
        let tracks = scenes(&test).theme_tracks(place(100), query).unwrap();
        let names = tracks.into_iter().filter_map(|track| track.names);
        names.map(|names| names.title).collect::<Vec<_>>()
    };
    assert_eq!(find("")[0], "town1");
    assert_eq!(find("SEA2 somebody"), ["sea2"]);
    assert_eq!(scenes(&test).theme_tracks(place(SCENE), ""), None);
}

#[test]
fn a_person_listens_to_a_track_of_a_theme() {
    let mut test = Test::new();
    test.does(with_characters("a"));
    let (file, _) = test.read(0).play();
    test.does(Input::Heard(file, Signal::Sounding));
    test.does(Input::Listen(track_id("rest")));
    assert_eq!(test.play().1.kind(), SourceKind::Youtube);
    assert_eq!(test.view().track.unwrap().title, "rest");
    assert_eq!(test.view().theme, None);

    // The person asked for music, so the players try again.
    test.does(Input::Music(false));
    test.does(Input::Available(SourceKind::Youtube, false));
    test.does(Input::Listen(track_id("battle")));
    assert!(test.orders.contains(&(SourceKind::Youtube, Order::Check)));
    assert_eq!(test.play().1.kind(), SourceKind::Files);
}

#[test]
fn a_theme_that_somebody_heard_is_given_to_store_once() {
    let mut test = with_a_theme();
    // Nobody knows about the theme before they read two scenes with the character.
    let (first, _) = test.read(0).play();
    test.does(Input::Heard(first, Signal::Sounding)).wait(5);
    assert!(scenes(&test).characters().list[0].tracks.is_empty());
    test.read(SCENE).wait(40);
    let theme = scenes(&test).characters().list.remove(0).tracks;
    let known = theme.len();
    assert!(known >= 3);
    assert_eq!(test.conductor.new_themes(), []);

    test.does(Input::Listen(theme[0].id.clone()));
    let (play, _) = test.play();
    test.does(Input::Heard(play, Signal::Sounding));
    let heard = HeardTheme {
        book: book("a"),
        place: place(100),
        tracks: theme.into_iter().map(|track| track.id).collect(),
    };
    assert_eq!(test.conductor.new_themes(), [heard]);
    let tracks = scenes(&test).characters().list.remove(0).tracks;
    assert_eq!(tracks.len(), known);
    assert_eq!(test.conductor.new_themes(), []);
}

#[test]
fn a_choice_from_another_device_plays_here_or_the_nearest_track_does() {
    let there = TrackId::try_from("there0000000".to_owned()).unwrap();
    let keeps = |test: &mut Test| {
        test.does(Input::Choices {
            book: book("a"),
            choices: BookChoices {
                lock: Some(there.clone()),
                ..BookChoices::default()
            },
        });
        test.view().book.unwrap().lock.unwrap()
    };
    let catalog = [
        video_of("A film", "alone", BATTLE),
        video_of("A series", "near", BATTLE),
    ];

    // The same recording has another ID here.
    let mut test = Test::new();
    let mut same = file("same", 1);
    same.others = vec![there.clone()];
    let pool = Pool::new(&catalog, vec![same.clone()], vec![], &BTreeMap::new());
    test.does(Input::Pool(Arc::new(pool)));
    let kept = keeps(&mut test);
    assert_eq!((kept.track, kept.is_here), (same.id, true));
    test.read(0);
    assert_eq!(test.play().1.kind(), SourceKind::Files);

    // Nobody has it here.
    let away = LocalTrack {
        id: there.clone(),
        title: "Far".to_owned(),
        album: Some("A series".to_owned()),
        files: Vec::new(),
        ..file("far", 0)
    };
    let mut test = Test::new();
    let pool = Pool::new(&catalog, vec![away], vec![], &BTreeMap::new());
    test.does(Input::Pool(Arc::new(pool)));
    let kept = keeps(&mut test);
    assert_eq!((kept.title.as_deref(), kept.is_here), (Some("Far"), false));
    test.read(0);
    assert_eq!(test.view().track.unwrap().title, "near");
    let Status::Playing(play) = test.view().status else {
        panic!("nothing plays");
    };
    assert_eq!(play.reasons[0], Reason::StandIn);
}

#[test]
fn a_theme_of_music_that_only_another_device_has_is_not_replaced() {
    let mut test = with_a_theme();
    test.does(Input::Choices {
        book: book("a"),
        choices: BookChoices {
            kept_themes: vec![(place(100), vec![track_id("gone")])],
            ..BookChoices::default()
        },
    });
    let (first, _) = test.read(0).play();
    test.does(Input::Heard(first, Signal::Sounding)).wait(5);
    test.read(SCENE).wait(40);
    let theme = scenes(&test).characters().list.remove(0).tracks;
    assert!(theme.len() >= 3, "this device still has a theme");
    test.does(Input::Listen(theme[0].id.clone()));
    let (play, _) = test.play();
    test.does(Input::Heard(play, Signal::Sounding));
    assert_eq!(test.conductor.new_themes(), []);
}
