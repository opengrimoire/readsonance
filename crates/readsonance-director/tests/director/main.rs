//! The rules of the director, seen from outside: events go in and commands come out.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

mod themes;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_director::{
    Change, Choices, Command, Config, Director, Event, FileId, NowPlaying, PlayId, Reason, Signal,
    Silence, Sound, Source, SourceKind, Status, Track, Trouble,
};
use readsonance_music::TagCorrection;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::{Amount, Function, Mood, Style, Tags, Vocals};
use readsonance_scenes::{CueSheet, Peak, Scene};

const BATTLE: &str =
    r#"{"mood":-0.5,"energy":0.9,"tension":0.9,"functions":{"combat":1,"danger":0.5}}"#;
const REST: &str = r#"{"mood":0.7,"energy":0.1,"tension":0.05,"functions":{"rest":1}}"#;
const TRAVEL: &str = r#"{"mood":0.4,"energy":0.5,"tension":0.2,"functions":{"travel":1}}"#;
/// Fits a scene of rest and a scene of travel.
const WALK: &str =
    r#"{"mood":0.5,"energy":0.3,"tension":0.1,"functions":{"rest":0.7,"travel":0.7}}"#;

const SCENE: u32 = 10_000;
const PAGE: u32 = 1000;

fn tags(text: &str) -> Tags {
    serde_json::from_str(text).unwrap()
}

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

fn id(name: &str) -> TrackId {
    format!("{name:0<12}").try_into().unwrap()
}

fn track(name: &str, number: i64, text: &str) -> Track {
    Track {
        id: id(name),
        sources: [Source::File(FileId(number))].into(),
        tags: tags(text),
        vocals: Some(Vocals::None),
        style: None,
        soundtrack: None,
        is_loop: false,
        length: Some(seconds(200)),
        peak: None,
    }
}

fn video(name: &str, video: &str, text: &str) -> Track {
    Track {
        sources: [Source::Youtube(format!("{video:0<11}").try_into().unwrap())].into(),
        ..track(name, 0, text)
    }
}

/// One scene of 10,000 characters for each text.
fn sheet(scenes: &[&str]) -> CueSheet {
    let scenes = (0..)
        .zip(scenes)
        .map(|(number, text)| Scene {
            start: place(number * SCENE),
            end: place((number + 1) * SCENE),
            words: 1800,
            peak: None,
            tags: tags(text),
        })
        .collect();
    CueSheet { method: 1, scenes }
}

struct Test {
    director: Director,
    now: Duration,
    commands: Vec<Command>,
}

impl Test {
    /// The music is on and the first page counts.
    fn new(scenes: &[&str], tracks: Vec<Track>) -> Self {
        let mut test = Self::before_reading(scenes, tracks);
        test.show(0).wait(4);
        test
    }

    fn before_reading(scenes: &[&str], tracks: Vec<Track>) -> Self {
        let mut test = Self {
            director: Director::new(Config::default(), 1, BTreeMap::new()),
            now: seconds(100_000),
            commands: Vec::new(),
        };
        let length = u32::try_from(scenes.len()).unwrap() * SCENE;
        test.does(Event::Tracks(tracks));
        test.does(Event::Players(
            [SourceKind::Files, SourceKind::Youtube].into(),
        ));
        test.does(Event::Opened(vec![length]));
        test.does(Event::Cues {
            sheet: sheet(scenes),
            complete: true,
        });
        test.does(Event::Music(true));
        test
    }

    fn does(&mut self, event: Event) -> &mut Self {
        self.commands = self.director.handle(self.now, event);
        self
    }

    /// Lets time pass, with every wake that the director asks for, and keeps the commands.
    fn wait(&mut self, time: u64) -> &mut Self {
        let end = self.now + seconds(time);
        self.commands.clear();
        while let Some(wake) = self.director.wake().filter(|wake| *wake <= end) {
            assert!(wake > self.now);
            self.now = wake;
            self.commands.extend(self.director.tick(wake));
        }
        self.now = end;
        self
    }

    /// Shows a page until it counts, also after a jump.
    fn read(&mut self, start: u32) -> &mut Self {
        self.show(start);
        self.wait(31)
    }

    fn show(&mut self, start: u32) -> &mut Self {
        self.does(Event::Shown {
            start: place(start),
            end: place(start + PAGE),
        })
    }

    fn signal(&mut self, signal: Signal) -> &mut Self {
        let play = self.playing().play;
        self.does(Event::Player(play, signal))
    }

    fn playing(&self) -> NowPlaying {
        match self.director.status() {
            Status::Playing(play) | Status::Planned(play) | Status::Paused(play) => play,
            status => panic!("nothing plays: {status:?}"),
        }
    }

    fn silence(&self) -> Silence {
        match self.director.status() {
            Status::Waiting { silence } => silence,
            status => panic!("not waiting: {status:?}"),
        }
    }

    fn is_playing(&self, name: &str) -> bool {
        self.playing().track == id(name)
    }

    /// The plays of the last step.
    fn plays(&self) -> Vec<(&TrackId, Change)> {
        self.commands
            .iter()
            .filter_map(|command| match command {
                Command::Play { track, change, .. } => Some((track, *change)),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn a_moment_that_passes_before_the_wake_is_asked_is_not_lost() {
    let mut test = Test::before_reading(&[REST], vec![track("rest", 1, REST)]);
    test.show(0);
    let settles = test.now + seconds(4);
    // The machine was busy, and the page counts already when the player asks.
    test.now = settles + seconds(1);
    assert_eq!(test.director.wake(), Some(settles));
    let commands = test.director.tick(test.now);
    assert!(matches!(commands[..], [Command::Play { .. }]));
    assert_eq!(test.director.wake(), Some(test.now + seconds(20)));
}

#[test]
fn a_track_that_fits_starts_when_the_page_counts() {
    let mut test = Test::before_reading(
        &[BATTLE],
        vec![track("rest", 1, REST), track("battle", 2, BATTLE)],
    );
    assert_eq!(test.silence(), Silence::Reading);
    test.show(0).wait(3);
    assert!(test.commands.is_empty());
    test.wait(1);
    assert_eq!(test.plays(), [(&id("battle"), Change::Continuation)]);
    assert!(matches!(test.playing().reasons[0], Reason::Fits(_)));
}

#[test]
fn a_wrong_track_does_not_play_even_when_there_is_no_other() {
    let test = Test::new(&[BATTLE], vec![track("rest", 1, REST)]);
    assert_eq!(test.silence(), Silence::NoFit);
    assert_eq!(Test::new(&[BATTLE], vec![]).silence(), Silence::NoTracks);
}

#[test]
fn a_new_scene_changes_a_track_that_does_not_fit_after_ninety_seconds() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, REST], tracks);
    test.signal(Signal::Sounding).wait(20);
    test.read(SCENE);
    assert!(matches!(test.director.status(), Status::Planned(_)));
    assert!(test.commands.is_empty());
    test.wait(38);
    assert!(test.is_playing("battle"));
    test.wait(1);
    assert_eq!(test.plays(), [(&id("rest"), Change::Scene)]);
}

#[test]
fn a_track_that_still_fits_goes_on_in_the_next_scene() {
    let tracks = vec![track("walk", 1, WALK), track("travel", 2, TRAVEL)];
    let mut test = Test::new(&[REST, TRAVEL], tracks);
    test.signal(Signal::Sounding).wait(150).read(SCENE).wait(60);
    assert!(test.is_playing("walk"));
    assert!(matches!(test.director.status(), Status::Playing(_)));
}

#[test]
fn a_look_at_another_place_does_not_change_the_music() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, REST, REST], tracks);
    test.signal(Signal::Sounding).wait(100);
    test.show(2 * SCENE + 5000).wait(20);
    test.show(0).wait(60);
    assert!(matches!(test.director.status(), Status::Playing(_)));
    assert!(test.is_playing("battle"));
}

#[test]
fn a_clash_ends_in_silence_and_a_weak_track_plays_to_its_end() {
    let mut test = Test::new(&[BATTLE, REST], vec![track("battle", 1, BATTLE)]);
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    assert!(matches!(test.commands[..], [Command::Stop(_)]));
    assert_eq!(test.silence(), Silence::NoFit);

    let weak = r#"{"mood":0.3,"energy":0.6,"tension":0.5}"#;
    let mut test = Test::new(&[weak, REST], vec![track("weak", 1, weak)]);
    test.signal(Signal::Sounding).wait(100).read(SCENE).wait(60);
    assert!(test.is_playing("weak"));
    test.signal(Signal::Ended);
    assert_eq!(test.silence(), Silence::NoFit);
}

#[test]
fn a_track_rests_unless_nothing_else_fits() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    let mut heard = vec![test.playing().track];
    for page in 1..4 {
        test.show(page * 100);
        test.signal(Signal::Sounding)
            .wait(200)
            .signal(Signal::Ended);
        heard.push(test.playing().track);
    }
    assert_ne!(heard[0], heard[1]);
    assert_eq!(heard[0], heard[2]);
    assert_eq!(heard[1], heard[3]);
    assert_eq!(test.playing().reasons[0], Reason::OnlyThisFits);
}

#[test]
fn a_loop_repeats_itself_but_not_for_ever() {
    let mut endless = track("endless", 1, BATTLE);
    endless.is_loop = true;
    let mut test = Test::new(&[BATTLE], vec![endless.clone()]);
    test.does(Event::Tracks(vec![endless, track("other", 2, BATTLE)]));
    let mut repeats = 0;
    while test.is_playing("endless") {
        test.signal(Signal::Sounding)
            .wait(200)
            .signal(Signal::Ended);
        test.show(repeats);
        repeats += 1;
    }
    // Three times 200 seconds are ten minutes.
    assert_eq!(repeats, 3);
}

#[test]
fn a_skip_changes_the_track_at_once_and_is_remembered() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    let first = test.playing().track;
    test.signal(Signal::Sounding).wait(5).does(Event::Skip);
    assert_eq!(test.plays().len(), 1);
    assert_eq!(test.plays()[0].1, Change::Person);
    assert_ne!(test.playing().track, first);
    test.does(Event::Skip);
    assert_eq!(test.silence(), Silence::NoFit);
}

#[test]
fn a_lock_wins_against_every_rule_except_a_block() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, BATTLE], tracks);
    let scene_lock = Choices {
        scene_locks: vec![(place(500), id("rest"))],
        ..Choices::default()
    };
    test.does(Event::Choices(scene_lock));
    assert_eq!(test.plays(), [(&id("rest"), Change::Person)]);
    assert_eq!(test.playing().reasons, [Reason::SceneLock]);
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    assert!(test.is_playing("battle"));

    let mut book_lock = Choices {
        book_lock: Some(id("rest")),
        ..Choices::default()
    };
    test.does(Event::Choices(book_lock.clone()));
    assert_eq!(test.playing().reasons, [Reason::BookLock]);
    book_lock.blocked = [id("rest")].into();
    test.does(Event::Choices(book_lock));
    assert!(test.is_playing("battle"));
}

/// A track of a soundtrack that no player of this device can play.
fn away(name: &str, soundtrack: &str, text: &str) -> Track {
    Track {
        sources: BTreeSet::new(),
        ..of(soundtrack, track(name, 0, text))
    }
}

fn of(soundtrack: &str, track: Track) -> Track {
    Track {
        soundtrack: Some(soundtrack.to_owned().try_into().unwrap()),
        ..track
    }
}

#[test]
fn the_same_soundtrack_plays_for_a_chosen_track_that_is_not_here() {
    let tracks = vec![
        track("battle", 1, BATTLE),
        track("fight", 2, BATTLE),
        of("sea", track("storm", 3, BATTLE)),
        away("wave", "sea", REST),
    ];
    let mut test = Test::before_reading(&[BATTLE, BATTLE], tracks);
    test.does(Event::Choices(Choices {
        scene_locks: vec![(place(SCENE + 500), id("wave"))],
        blocked: [id("storm")].into(),
        ..Choices::default()
    }));
    test.show(0).wait(4);
    assert_ne!(test.playing().reasons[0], Reason::StandIn);

    // The music that plays fits the next scene too, but the person chose something for it.
    test.does(Event::Choices(Choices {
        scene_locks: vec![(place(SCENE + 500), id("wave"))],
        ..Choices::default()
    }));
    let before = test.playing().track;
    assert_ne!(before, id("storm"));
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    assert!(test.is_playing("storm"));
    assert_eq!(test.playing().reasons[0], Reason::StandIn);

    // Without the choice it is a normal track.
    test.does(Event::Choices(Choices::default()));
    assert!(test.is_playing("storm"));
    assert_ne!(test.playing().reasons[0], Reason::StandIn);
}

#[test]
fn a_chosen_track_that_is_not_here_leaves_the_normal_choice_without_its_soundtrack() {
    let tracks = vec![
        track("battle", 1, BATTLE),
        of("sea", track("calm", 2, REST)),
        away("wave", "sea", BATTLE),
    ];
    let mut test = Test::before_reading(&[BATTLE], tracks);
    test.does(Event::Choices(Choices {
        book_lock: Some(id("wave")),
        ..Choices::default()
    }));
    test.show(0).wait(4);
    assert!(test.is_playing("battle"));
    assert_ne!(test.playing().reasons[0], Reason::StandIn);
}

#[test]
fn speech_never_plays_and_songs_only_with_permission() {
    let with = |name, number, vocals| Track {
        vocals,
        ..track(name, number, BATTLE)
    };
    let tracks = vec![
        with("speech", 1, Some(Vocals::Speech)),
        with("song", 2, Some(Vocals::Lyrics)),
    ];
    let mut test = Test::new(&[BATTLE], tracks);
    assert_eq!(test.silence(), Silence::NoTracks);
    test.does(Event::Choices(Choices {
        lyrics: true,
        ..Choices::default()
    }));
    assert!(test.is_playing("song"));
}

#[test]
fn a_track_with_an_unknown_voice_waits_until_somebody_checks_it() {
    let unknown = Track {
        vocals: None,
        ..track("unknown", 1, BATTLE)
    };
    let mut test = Test::new(&[BATTLE], vec![unknown]);
    assert_eq!(test.silence(), Silence::NoTracks);
    test.does(Event::Tracks(vec![track("unknown", 1, BATTLE)]));
    assert!(test.is_playing("unknown"));
}

#[test]
fn a_jingle_plays_only_when_it_repeats_or_when_the_person_asks_for_it() {
    let jingle = Track {
        length: Some(seconds(15)),
        ..track("jingle", 1, BATTLE)
    };
    let repeats = Track {
        is_loop: true,
        ..jingle.clone()
    };
    let mut test = Test::new(&[BATTLE], vec![jingle.clone()]);
    assert_eq!(test.silence(), Silence::NoTracks);
    test.does(Event::Choices(Choices {
        book_lock: Some(id("jingle")),
        ..Choices::default()
    }));
    assert!(test.is_playing("jingle"));
    assert!(Test::new(&[BATTLE], vec![repeats]).is_playing("jingle"));
}

#[test]
fn a_style_leaves_out_the_other_styles() {
    let with = |name, number, style| Track {
        style: Some(style),
        ..track(name, number, BATTLE)
    };
    let tracks = vec![with("anime", 1, Style::Anime), with("game", 2, Style::Game)];
    let mut test = Test::new(&[BATTLE], tracks);
    for (style, name) in [(Style::Game, "game"), (Style::Anime, "anime")] {
        test.does(Event::Choices(Choices {
            style: Some(style),
            ..Choices::default()
        }));
        assert!(test.is_playing(name));
    }
}

#[test]
fn a_peak_arrives_with_the_peak_of_the_scene() {
    let mut peaked = track("peaked", 1, BATTLE);
    peaked.length = Some(seconds(300));
    peaked.peak = Some(seconds(150));
    let mut test = Test::before_reading(&[BATTLE], vec![peaked]);
    let mut cues = sheet(&[BATTLE]);
    cues.scenes[0].peak = Some(Peak {
        at: place(1800),
        words_before: 300,
    });
    test.does(Event::Cues {
        sheet: cues,
        complete: true,
    });
    test.show(0).wait(4);
    let [Command::Play { from, .. }] = &test.commands[..] else {
        panic!("{:?}", test.commands);
    };
    // The peak of the scene is 1,800 characters away at 18 per second, less the 4 that passed.
    assert_eq!(from.as_secs(), 150 - 96);
    assert!(test.playing().reasons.contains(&Reason::PeakInTime));
}

#[test]
fn a_pause_keeps_the_track_until_the_person_continues() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE, REST], tracks);
    let play = test.playing().play;
    test.signal(Signal::Sounding).does(Event::Pause);
    assert_eq!(test.commands, [Command::Pause(play)]);
    test.read(SCENE).wait(4000);
    assert!(test.commands.is_empty());
    test.show(0).does(Event::Resume);
    assert_eq!(test.commands, [Command::Resume(play)]);

    // The track ends just when the person pauses.
    test.signal(Signal::Paused).signal(Signal::Ended);
    assert!(test.commands.is_empty());
    test.read(PAGE).does(Event::Resume);
    assert_eq!(test.plays().len(), 1);
}

#[test]
fn a_blocked_track_does_not_continue_after_a_pause() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    let first = test.playing().track;
    test.signal(Signal::Sounding).does(Event::Pause);
    test.does(Event::Choices(Choices {
        blocked: [first.clone()].into(),
        ..Choices::default()
    }));
    assert!(test.commands.is_empty());
    test.does(Event::Resume);
    assert_eq!(test.plays().len(), 1);
    assert_ne!(test.playing().track, first);
}

#[test]
fn sources_that_fail_are_left_alone() {
    let tracks: Vec<Track> = (0..5)
        .map(|number| video(&format!("video{number}"), &format!("v{number}"), BATTLE))
        .collect();
    let mut test = Test::new(&[BATTLE], tracks.clone());
    test.signal(Signal::Failed).signal(Signal::Failed);
    assert_eq!(test.plays().len(), 1);
    // The files still work, but no file fits.
    test.signal(Signal::Failed);
    assert_eq!(test.silence(), Silence::NoTracks);

    let mut test = Test::new(&[BATTLE], tracks);
    test.does(Event::Players([SourceKind::Youtube].into()));
    for _ in 0..3 {
        test.signal(Signal::Failed);
    }
    let failing = Status::Unavailable {
        trouble: Trouble::Failing,
    };
    assert_eq!(test.director.status(), failing);
    test.does(Event::Resume);
    assert_eq!(test.plays().len(), 1);
}

#[test]
fn a_player_that_does_not_answer_counts_as_a_failure() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::before_reading(&[BATTLE], tracks);
    test.show(0).wait(4);
    let first = test.playing();
    test.wait(20);
    assert_eq!(test.commands[0], Command::Stop(first.play));
    assert_ne!(test.playing().track, first.track);
}

#[test]
fn a_taken_or_closed_player_waits_for_the_person() {
    let mut test = Test::new(
        &[BATTLE],
        vec![video("video", "v", BATTLE), track("rest", 1, REST)],
    );
    test.signal(Signal::Sounding).signal(Signal::Taken);
    test.read(PAGE).wait(600);
    assert!(test.commands.is_empty());
    let trouble = Trouble::Taken;
    assert_eq!(test.director.status(), Status::Unavailable { trouble });
    test.does(Event::Resume).signal(Signal::Sounding);
    test.does(Event::Players([SourceKind::Files].into()));
    let trouble = Trouble::Lost;
    assert_eq!(test.director.status(), Status::Unavailable { trouble });
    test.does(Event::Players(
        [SourceKind::Files, SourceKind::Youtube].into(),
    ));
    assert!(test.is_playing("video"));
}

#[test]
fn an_unknown_place_waits_for_the_analysis_and_keeps_the_track() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::before_reading(&[BATTLE, REST], tracks);
    let part = |scenes: &[&str]| Event::Cues {
        sheet: sheet(scenes),
        complete: false,
    };
    test.does(part(&[])).read(0);
    assert_eq!(test.silence(), Silence::Analysis);
    test.does(part(&[BATTLE]));
    assert!(test.is_playing("battle"));
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    assert!(test.commands.is_empty());
    test.does(part(&[BATTLE, REST]));
    assert_eq!(test.plays(), [(&id("rest"), Change::Scene)]);
}

#[test]
fn a_late_message_about_another_play_does_nothing() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    let old = test.playing().play;
    test.signal(Signal::Ended);
    let before = test.director.status();
    for signal in [Signal::Ended, Signal::Failed, Signal::Paused, Signal::Taken] {
        test.does(Event::Player(old, signal));
        assert!(test.commands.is_empty());
        assert_eq!(test.director.status(), before);
    }
}

#[test]
fn the_music_ends_with_the_book() {
    let mut test = Test::new(&[BATTLE], vec![track("one", 1, BATTLE)]);
    test.signal(Signal::Sounding).does(Event::Closed);
    assert!(matches!(test.commands[..], [Command::Stop(_)]));
    assert_eq!(test.silence(), Silence::Reading);
}

#[test]
fn nothing_follows_a_track_when_the_person_is_gone() {
    let tracks = vec![
        track("battle", 1, BATTLE),
        track("fight", 2, BATTLE),
        track("rest", 3, REST),
    ];
    let mut test = Test::new(&[BATTLE, REST], tracks.clone());
    test.signal(Signal::Sounding).does(Event::Gone).wait(100);
    assert!(test.commands.is_empty());
    test.signal(Signal::Ended);
    assert_eq!(test.silence(), Silence::Idle);
    test.does(Event::Tracks(tracks.clone())).wait(3600);
    assert_eq!(test.silence(), Silence::Idle);
    // The same page as before is enough to know that they are back.
    test.show(0);
    assert_eq!(test.plays().len(), 1);

    test.does(Event::Gone).signal(Signal::Failed);
    assert_eq!(test.silence(), Silence::Idle);
    test.does(Event::Skip).does(Event::Resume);
    assert!(test.is_playing("battle") || test.is_playing("fight"));

    // The new scene waits for them too.
    let mut test = Test::new(&[BATTLE, REST], tracks);
    test.signal(Signal::Sounding).wait(20).read(SCENE);
    assert!(matches!(test.director.status(), Status::Planned(_)));
    test.does(Event::Gone).wait(200);
    assert!(test.commands.is_empty());
    test.show(SCENE);
    assert_eq!(test.plays(), [(&id("rest"), Change::Scene)]);
}

/// A small generator of repeatable numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }

    fn event(&mut self, plays: u64) -> Event {
        // Most messages are about the last plays, and some about older ones.
        let play = PlayId(plays.saturating_sub(self.below(3)));
        let offset = u32::try_from(self.below(u64::from(4 * SCENE))).unwrap();
        match self.below(25) {
            0 => Event::Music(self.below(4) > 0),
            1 => Event::Pause,
            2 | 3 => Event::Resume,
            4 => Event::Skip,
            5 => Event::Choices(self.choices()),
            6 => Event::Players(match self.below(4) {
                0 => BTreeSet::new(),
                1 => [SourceKind::Files].into(),
                _ => [SourceKind::Files, SourceKind::Youtube].into(),
            }),
            7 => Event::Cues {
                sheet: sheet(&[BATTLE, REST, TRAVEL, BATTLE][..self.below(5) as usize]),
                complete: self.below(2) == 0,
            },
            8 if self.below(4) == 0 => Event::Closed,
            9 if self.below(4) == 0 => Event::Opened(vec![4 * SCENE]),
            10..=14 => Event::Player(
                play,
                [
                    Signal::Holding,
                    Signal::Blocked,
                    Signal::Failed,
                    Signal::Paused,
                    Signal::Resumed,
                    Signal::Taken,
                ][self.below(6) as usize],
            ),
            15 | 16 => Event::Player(play, Signal::Ended),
            17..=19 => Event::Player(play, Signal::Sounding),
            20 => Event::Gone,
            _ => Event::Shown {
                start: place(offset),
                end: place(offset + PAGE),
            },
        }
    }

    fn choices(&mut self) -> Choices {
        let scene_tags = match self.below(3) {
            0 => vec![(place(SCENE + 5), TagCorrection::Energy(None))],
            1 => vec![(place(5), TagCorrection::Mood(Some(Mood::clamped(1.0))))],
            _ => Vec::new(),
        };
        let mut name = || id(&format!("t{}", self.below(12)));
        Choices {
            blocked: [name(), name()].into(),
            book_lock: (name() == id("t1")).then(|| id("t2")),
            scene_locks: vec![(place(SCENE + 5), name())],
            scene_tags,
            ..Choices::default()
        }
    }
}

#[test]
fn no_order_of_events_breaks_the_rules() {
    let tracks: Vec<Track> = (0..12)
        .map(|number: i64| {
            let text = [BATTLE, REST, WALK][usize::try_from(number % 3).unwrap()];
            let name = format!("t{number}");
            if number % 2 == 0 {
                video(&name, &format!("v{number}"), text)
            } else {
                track(&name, number, text)
            }
        })
        .collect();
    let mut plays = 0;
    for seed in 1..400 {
        let mut random = Random(seed * 0x9E37_79B9);
        let mut test = Test::before_reading(&[BATTLE, REST, TRAVEL, BATTLE], tracks.clone());
        let mut last = 0;
        let mut choices = Choices::default();
        let mut is_gone = false;
        for _ in 0..250 {
            let before = test.director.status();
            let event = if random.below(3) == 0 {
                test.now += Duration::from_millis(random.below(90_000));
                test.commands = test.director.tick(test.now);
                None
            } else {
                let event = random.event(last);
                if let Event::Choices(new) = &event {
                    choices = new.clone();
                }
                match event {
                    Event::Gone => is_gone = true,
                    Event::Shown { .. }
                    | Event::Opened(_)
                    | Event::Closed
                    | Event::Music(true)
                    | Event::Resume
                    | Event::Skip => is_gone = false,
                    _ => {}
                }
                test.does(event.clone());
                Some(event)
            };
            let status = test.director.status();
            let context = format!("seed {seed}: {before:?}, {event:?} -> {status:?}");
            if let Status::Playing(play) | Status::Planned(play) | Status::Paused(play) = &status {
                let chosen = match play.reasons[..] {
                    [Reason::SceneLock] => test.director.scene_here(test.now).unwrap().1,
                    [Reason::BookLock] => choices.book_lock.as_ref(),
                    _ => Some(&play.track),
                };
                assert_eq!(chosen, Some(&play.track), "{context}");
                assert!(!play.reasons.is_empty(), "{context}");
            }
            if let Some(wake) = test.director.wake() {
                assert!(wake > test.now, "{context}");
            }
            let started: Vec<_> = test
                .commands
                .iter()
                .filter_map(|command| match command {
                    Command::Play { play, track, .. } => Some((*play, track)),
                    _ => None,
                })
                .collect();
            assert!(started.len() <= 1, "{context}");
            assert!(started.is_empty() || !is_gone, "{context}");
            for (play, track) in started {
                plays += 1;
                assert_eq!(play.0, last + 1, "{context}");
                last = play.0;
                assert!(!choices.blocked.contains(track), "{context}");
                let (Status::Playing(playing) | Status::Planned(playing)) = &status else {
                    panic!("{context}");
                };
                assert_eq!((playing.play, &playing.track), (play, track), "{context}");
                assert_eq!(playing.sound, Sound::Starting, "{context}");
                assert!(!playing.reasons.is_empty(), "{context}");
                let asked = matches!(
                    event,
                    Some(
                        Event::Resume
                            | Event::Skip
                            | Event::Music(true)
                            | Event::Players(_)
                            | Event::Player(_, Signal::Resumed)
                    )
                );
                let needs_the_person = matches!(
                    before,
                    Status::Off | Status::Paused(_) | Status::Unavailable { .. }
                );
                assert!(asked || !needs_the_person, "{context}");
            }
        }
    }
    assert!(plays > 1000, "the test tries little: {plays}");
}

#[test]
fn a_track_that_the_person_locked_needs_no_analysis() {
    let mut test = Test::new(&[], vec![track("battle", 1, BATTLE)]);
    test.does(Event::Opened(vec![SCENE])).show(0).wait(4);
    assert_eq!(test.silence(), Silence::Analysis);
    test.does(Event::Choices(Choices {
        book_lock: Some(id("battle")),
        ..Choices::default()
    }));
    assert_eq!(test.playing().reasons, [Reason::BookLock]);
}

#[test]
fn the_reason_is_always_about_the_scene_that_the_person_reads() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, REST, BATTLE], tracks);
    test.signal(Signal::Sounding);
    let of_battle = test.playing().reasons;
    // The person keeps the track for the book, so it stays in a scene that it does not fit.
    test.does(Event::Choices(Choices {
        book_lock: Some(id("battle")),
        ..Choices::default()
    }));
    assert_eq!(test.playing().reasons, [Reason::BookLock]);
    test.wait(100).read(SCENE);
    assert!(test.is_playing("battle"));
    assert_eq!(test.playing().reasons, [Reason::BookLock]);
    // The choice was the only reason for the track to stay.
    test.does(Event::Choices(Choices::default()));
    assert!(test.is_playing("rest"));

    test.signal(Signal::Sounding).wait(100).read(2 * SCENE);
    assert!(test.is_playing("battle"));
    // It was heard a short time ago, which is one more thing to say.
    assert_eq!(test.playing().reasons[0], Reason::OnlyThisFits);
    assert_eq!(test.playing().reasons[1..], of_battle);
}

#[test]
fn a_track_that_goes_on_without_a_fit_says_so() {
    let tracks = vec![track("walk", 1, WALK)];
    let mut test = Test::new(&[REST, TRAVEL, BATTLE], tracks);
    test.signal(Signal::Sounding);
    let of_rest = test.playing().reasons;
    test.wait(100).read(SCENE);
    assert_ne!(test.playing().reasons, of_rest);
    assert!(matches!(test.playing().reasons[0], Reason::Fits(_)));

    let half = r#"{"mood":0.5,"energy":0.3,"functions":{"combat":1}}"#;
    let mut test = Test::new(&[REST, half], vec![track("rest", 1, REST)]);
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    assert_eq!(test.playing().reasons, [Reason::ToItsEnd]);
}

#[test]
fn a_pause_keeps_the_reason_up_to_date() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    test.signal(Signal::Sounding);
    let playing = test.playing();
    let keep = |track: &TrackId| {
        Event::Choices(Choices {
            scene_locks: vec![(place(50), track.clone())],
            ..Choices::default()
        })
    };
    test.does(Event::Pause).does(keep(&playing.track));
    assert_eq!(test.playing().reasons, [Reason::SceneLock]);
    let other = if test.is_playing("one") { "two" } else { "one" };
    test.does(keep(&id(other)));
    assert_eq!(test.playing().reasons, playing.reasons);
}

#[test]
fn new_tracks_do_not_change_the_reason() {
    let tracks = vec![track("one", 1, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks.clone());
    test.signal(Signal::Sounding).wait(100);
    test.signal(Signal::Ended);
    let before = test.playing().reasons;
    assert_eq!(before[0], Reason::OnlyThisFits);
    test.does(Event::Tracks(tracks));
    assert_eq!(test.playing().reasons, before);
}

#[test]
fn a_skip_does_not_restart_the_track_that_the_person_chose() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE], tracks);
    test.does(Event::Choices(Choices {
        book_lock: Some(id("one")),
        ..Choices::default()
    }));
    let play = test.playing().play;
    test.signal(Signal::Sounding).wait(5).does(Event::Skip);
    assert_eq!(test.commands, []);
    assert_eq!(test.playing().play, play);
}

#[test]
fn a_choice_follows_its_scene_when_the_borders_move() {
    let tracks = vec![track("one", 1, BATTLE), track("two", 2, BATTLE)];
    let mut test = Test::new(&[BATTLE, REST], tracks);
    test.signal(Signal::Sounding);
    let other = if test.is_playing("one") { "two" } else { "one" };
    // The choice belongs to the second scene, until the two become one.
    test.does(Event::Choices(Choices {
        scene_locks: vec![(place(SCENE + 5), id(other))],
        ..Choices::default()
    }));
    assert!(!test.is_playing(other));
    let whole = Scene {
        end: place(2 * SCENE),
        ..sheet(&[BATTLE]).scenes.remove(0)
    };
    test.does(Event::Cues {
        sheet: CueSheet {
            scenes: vec![whole],
            ..sheet(&[])
        },
        complete: true,
    });
    assert!(test.is_playing(other));
    assert_eq!(test.playing().reasons, [Reason::SceneLock]);
}

/// Says something about the scene at an offset.
fn corrected(offset: u32, corrections: Vec<TagCorrection>) -> Event {
    let at = |correction| (place(offset), correction);
    Event::Choices(Choices {
        scene_tags: corrections.into_iter().map(at).collect(),
        ..Choices::default()
    })
}

/// What a person says to turn a battle into a rest.
fn calm() -> Vec<TagCorrection> {
    vec![
        TagCorrection::Mood(Some(Mood::clamped(0.7))),
        TagCorrection::Energy(Some(Amount::clamped(0.1))),
        TagCorrection::Tension(Some(Amount::clamped(0.05))),
        TagCorrection::Functions(Some([Function::Rest].into())),
    ]
}

#[test]
fn a_corrected_scene_gets_other_music() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, REST], tracks);
    test.signal(Signal::Sounding).wait(20);
    test.does(corrected(50, calm()));
    assert!(matches!(test.director.status(), Status::Planned(_)));
    test.wait(75);
    assert_eq!(test.plays(), [(&id("rest"), Change::Scene)]);

    test.signal(Signal::Sounding).wait(100);
    test.does(corrected(50, Vec::new()));
    assert_eq!(test.plays(), [(&id("battle"), Change::Scene)]);
}

#[test]
fn a_correction_of_another_scene_changes_nothing_here() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, BATTLE], tracks);
    test.signal(Signal::Sounding).wait(100);
    test.does(corrected(SCENE + 50, calm()));
    assert!(matches!(test.director.status(), Status::Playing(_)));
    assert_eq!(test.commands, []);
}

#[test]
fn a_correction_during_a_pause_counts_after_it() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE], tracks);
    test.signal(Signal::Sounding).wait(100).does(Event::Pause);
    test.does(corrected(50, calm()));
    assert!(matches!(test.director.status(), Status::Paused(_)));
    test.does(Event::Resume);
    assert_eq!(test.plays(), [(&id("rest"), Change::Scene)]);
}

#[test]
fn the_analysis_never_changes_the_music_of_the_scene_that_is_read() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE], tracks);
    test.signal(Signal::Sounding).wait(100);
    test.does(Event::Cues {
        sheet: sheet(&[REST]),
        complete: true,
    });
    assert!(matches!(test.director.status(), Status::Playing(_)));
    assert_eq!(test.commands, []);
}

#[test]
fn a_track_that_started_before_the_analysis_is_compared_with_its_scene() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::before_reading(&[BATTLE], tracks);
    let nothing_known = Event::Cues {
        sheet: sheet(&[]),
        complete: false,
    };
    test.does(nothing_known).does(Event::Choices(Choices {
        book_lock: Some(id("rest")),
        ..Choices::default()
    }));
    test.show(0).wait(4);
    test.signal(Signal::Sounding).wait(100);
    test.does(Event::Choices(Choices::default()));
    assert!(test.is_playing("rest"));
    test.does(Event::Cues {
        sheet: sheet(&[BATTLE]),
        complete: true,
    });
    assert_eq!(test.plays(), [(&id("battle"), Change::Scene)]);
}

#[test]
fn the_newest_correction_of_a_part_wins_and_the_other_parts_stay() {
    let mut test = Test::new(&[BATTLE], vec![track("battle", 1, BATTLE)]);
    let mood = |value: f32| TagCorrection::Mood(Some(Mood::clamped(value)));
    test.does(corrected(50, vec![mood(0.5), mood(-1.0)]));
    let plan = test.director.plan(test.now);
    let scene = plan.scene(place(0)).unwrap();
    assert_eq!(scene.said, [mood(0.5)]);
    assert_eq!(scene.tags.mood, Some(Mood::clamped(0.5)));
    assert_eq!(scene.tags.energy, tags(BATTLE).energy);
}

#[test]
fn the_plan_tells_nothing_about_the_story_ahead() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::before_reading(&[BATTLE, REST, TRAVEL], tracks);
    test.does(Event::Choices(Choices {
        scene_locks: vec![(place(SCENE + 5), id("rest"))],
        ..Choices::default()
    }));
    let plan = test.director.plan(test.now).scenes();
    assert_eq!(plan.here, None);
    assert!(plan.scenes.iter().all(|scene| scene.start.is_none()));

    test.show(SCENE).wait(4);
    let plan = test.director.plan(test.now);
    let scenes = plan.scenes();
    assert_eq!((scenes.here, scenes.complete), (Some(1), true));
    let starts: Vec<_> = scenes.scenes.iter().map(|scene| scene.start).collect();
    assert_eq!(starts, [Some(place(0)), Some(place(SCENE)), None]);
    let music: Vec<_> = (scenes.scenes.iter())
        .map(|s| (s.has_music, s.is_kept))
        .collect();
    assert_eq!(music, [(true, false), (true, true), (false, false)]);
    // A place inside of a scene ahead gives nothing, also when somebody guesses it.
    for ahead in [2 * SCENE, 2 * SCENE + 77, 90 * SCENE] {
        assert_eq!(plan.scene(place(ahead)), None);
        assert_eq!(plan.tracks(place(ahead)), None);
    }
}

#[test]
fn the_plan_says_what_plays_in_each_scene() {
    let tracks = vec![track("battle", 1, BATTLE), track("rest", 2, REST)];
    let mut test = Test::new(&[BATTLE, REST, BATTLE], tracks);
    test.signal(Signal::Sounding).wait(100).read(SCENE);
    test.signal(Signal::Sounding).wait(100).does(Event::Skip);
    // The rest is skipped, so nothing fits here. In the past scene the skip does not count.
    test.read(2 * SCENE).does(Event::Skip);
    let plan = test.director.plan(test.now);
    let track_of = |offset| plan.scene(place(offset)).unwrap().track.unwrap().0;
    assert_eq!(track_of(0), id("battle"));
    assert_eq!(track_of(SCENE), id("rest"));
    let past = plan.scene(place(SCENE + 9)).unwrap();
    assert_eq!((past.start, past.end), (place(SCENE), place(2 * SCENE)));
    assert_eq!((past.middle, past.is_here), ((0, SCENE + SCENE / 2), false));
    assert!(plan.scene(place(2 * SCENE)).unwrap().is_here);
}

#[test]
fn the_plan_shows_the_track_that_plays_even_when_it_does_not_fit() {
    let tracks = vec![track("walk", 1, WALK), track("rest", 2, REST)];
    let mut test = Test::new(&[TRAVEL, TRAVEL], tracks);
    test.signal(Signal::Sounding);
    let playing = test.playing();
    let plan = test.director.plan(test.now);
    let shown = plan.scene(place(0)).unwrap().track;
    assert_eq!(shown, Some((playing.track, playing.reasons)));
}

#[test]
fn the_tracks_for_a_scene_start_with_the_best_fit() {
    let mut song = track("song", 3, BATTLE);
    song.vocals = Some(Vocals::Lyrics);
    let tracks = vec![
        track("rest", 1, REST),
        track("battle", 2, BATTLE),
        song,
        track("never", 4, BATTLE),
    ];
    let mut test = Test::new(&[BATTLE], tracks);
    test.does(Event::Choices(Choices {
        blocked: [id("never")].into(),
        ..Choices::default()
    }));
    let plan = test.director.plan(test.now);
    let tracks = plan.tracks(place(0)).unwrap();
    let names: Vec<_> = tracks.iter().map(|t| (t.track.clone(), t.fits)).collect();
    // The song fits, but the book has no songs with words.
    assert_eq!(
        names,
        [
            (id("battle"), true),
            (id("rest"), false),
            (id("song"), false)
        ]
    );
    test.does(Event::Players(BTreeSet::new()));
    assert_eq!(test.director.plan(test.now).tracks(place(0)), Some(vec![]));
}

#[test]
#[ignore = "measures the time of a long book with many tracks"]
fn the_plan_of_a_long_book_is_fast() {
    let scenes: Vec<&str> = (0..1000).map(|n| [BATTLE, REST, TRAVEL][n % 3]).collect();
    for (name, text) in [("all fit nothing", "{}"), ("some fit", REST)] {
        let tracks = (0..2000)
            .map(|n| track(&format!("t{n}"), n, text))
            .collect();
        let test = Test::new(&scenes, tracks);
        let start = std::time::Instant::now();
        let plan = test.director.plan(test.now);
        let copied = start.elapsed();
        let music = plan.scenes().scenes.iter().filter(|s| s.has_music).count();
        println!("{name}: {copied:?} to copy, {:?}, {music}", start.elapsed());
    }
}
