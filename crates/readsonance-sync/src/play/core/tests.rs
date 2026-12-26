#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::collections::BTreeSet;
use std::time::Duration;

use readsonance_director::{FileId, NowPlaying, PlayId, Silence, Sound, Source};
use readsonance_playback::BookMusic;

use super::*;

fn device(letter: char) -> DeviceId {
    DeviceId::try_from(letter.to_string().repeat(32)).unwrap()
}

fn book(letter: char) -> BookId {
    BookId::try_from(letter.to_string().repeat(64)).unwrap()
}

fn view(status: Status, open: Option<BookId>) -> View {
    View {
        status,
        track: None,
        theme: None,
        theme_place: None,
        volume: 0.7,
        available: BTreeSet::new(),
        wanted: BTreeSet::new(),
        book: open.map(|id| BookMusic {
            id,
            style: None,
            lyrics: false,
            lock: None,
            revision: 0,
            scene: None,
        }),
    }
}

fn at(offset: u32) -> Locator {
    Locator {
        section: 0,
        offset,
        context: 0,
    }
}

fn shown(id: char, offset: u32) -> Read {
    Read::Shown {
        book: book(id),
        start: at(offset),
        end: at(offset + 10),
    }
}

fn opened(id: char) -> Read {
    Read::Opened {
        book: book(id),
        sections: vec![1_000],
    }
}

/// One device, with the time in the hand of the test.
struct Test {
    core: Core,
    now: Instant,
}

impl Test {
    fn new() -> Self {
        Self {
            core: Core::new(Times::default(), view(Status::Off, None)),
            now: Instant::now(),
        }
    }

    /// A device with an open book and music.
    fn reading(id: char) -> Self {
        let mut test = Self::new();
        test.core.read(opened(id));
        test.core.read(shown(id, 100));
        test.plays(id);
        test.core.effects();
        test
    }

    fn plays(&mut self, id: char) {
        let status = Status::Waiting {
            silence: Silence::NoFit,
        };
        self.core.changed(view(status, Some(book(id))));
    }

    fn wait(&mut self, seconds: u64) -> Vec<Effect> {
        let end = self.now + Duration::from_secs(seconds);
        let mut effects = Vec::new();
        while let Some(wake) = self.core.wake()
            && wake <= end
        {
            self.now = wake;
            self.core.tick(wake);
            effects.extend(self.core.effects());
        }
        self.now = end;
        effects
    }

    /// Joins the computer `c`, which accepts.
    fn joined(id: char) -> (Self, LineId) {
        let mut test = Self::reading(id);
        test.core.play_on(device('c'), false, 7);
        let line = call(&test.core.effects());
        test.core.called(test.now, line, Ok(()));
        test.core.effects();
        test.core.heard(test.now, line, welcome(true, None));
        (test, line)
    }

    /// Plays for the phone `a` with the token 7.
    fn serving() -> (Self, LineId) {
        let mut test = Self::new();
        let line = test.visited('a', 7, Manner::Asked);
        test.core.heard(test.now, line, open_message('b'));
        test.core.effects();
        (test, line)
    }

    fn visited(&mut self, from: char, token: Token, manner: Manner) -> LineId {
        let line = self.core.visit(self.now, device(from));
        self.core
            .heard(self.now, line, Message::Start { token, manner });
        line
    }
}

fn welcome(is_new: bool, open: Option<char>) -> Message {
    Message::Welcome {
        is_new,
        book: open.map(book),
    }
}

fn open_message(id: char) -> Message {
    Message::Opened {
        book: book(id),
        sections: vec![1_000],
    }
}

fn call(effects: &[Effect]) -> LineId {
    let call = effects.iter().find_map(|effect| match effect {
        Effect::Call { line, .. } => Some(*line),
        _ => None,
    });
    call.expect("a call")
}

fn sent(effects: &[Effect]) -> Vec<Message> {
    let sent = effects.iter().filter_map(|effect| match effect {
        Effect::Send(_, message) => Some(message.clone()),
        _ => None,
    });
    sent.collect()
}

/// What the music of this device got, in short words.
fn music(effects: &[Effect]) -> Vec<String> {
    let words = effects.iter().filter_map(|effect| match effect {
        Effect::Open { book, .. } => Some(format!("open {}", &book.to_string()[..1])),
        Effect::Session(Input::Music(on)) => Some(format!("music {on}")),
        Effect::Session(Input::Closed) => Some("close".to_owned()),
        Effect::Session(Input::Shown { start, .. }) => Some(format!("shown {}", start.offset)),
        Effect::Session(Input::Gone) => Some("gone".to_owned()),
        Effect::Session(Input::Skip) => Some("skip".to_owned()),
        Effect::Session(_) => Some("other".to_owned()),
        _ => None,
    });
    words.collect()
}

fn playing(open: char) -> View {
    let now = NowPlaying {
        play: PlayId(1),
        track: "aaaaaaaaaaaa".to_owned().try_into().unwrap(),
        source: Source::File(FileId(1)),
        reasons: Vec::new(),
        sound: Sound::Sounding,
    };
    view(Status::Playing(now), Some(book(open)))
}

#[test]
fn the_music_moves_to_the_other_device_after_it_accepts() {
    let mut test = Test::reading('b');
    test.core.play_on(device('c'), false, 7);
    let effects = test.core.effects();
    assert!(
        music(&effects).is_empty(),
        "nothing changes before the answer"
    );
    let line = call(&effects);
    test.core.called(test.now, line, Ok(()));
    let start = Message::Start {
        token: 7,
        manner: Manner::Asked,
    };
    assert_eq!(sent(&test.core.effects()), [start]);

    test.core.heard(test.now, line, welcome(true, None));
    let effects = test.core.effects();
    assert_eq!(music(&effects), ["music false"]);
    let place = Message::Shown {
        start: at(100),
        end: at(110),
    };
    let on = Message::Pressed(Press::Music(true));
    assert_eq!(sent(&effects), [open_message('b'), place, on]);
    assert!(matches!(effects[0], Effect::Session(_)), "silence first");
}

#[test]
fn music_that_is_off_stays_off_on_the_other_device() {
    let mut test = Test::reading('b');
    test.core.changed(view(Status::Off, Some(book('b'))));
    test.core.play_on(device('c'), false, 7);
    let line = call(&test.core.effects());
    test.core.called(test.now, line, Ok(()));
    test.core.heard(test.now, line, welcome(true, None));
    let messages = sent(&test.core.effects());
    assert!(
        !messages
            .iter()
            .any(|one| matches!(one, Message::Pressed(_)))
    );
}

#[test]
fn a_call_that_fails_changes_nothing_here() {
    let mut test = Test::reading('b');
    test.core.play_on(device('c'), false, 7);
    let line = call(&test.core.effects());
    test.core.called(test.now, line, Err(Trouble::Away));
    assert!(test.core.effects().is_empty());
    let notice = Notice {
        device: device('c'),
        why: Why::Failed(Trouble::Away),
    };
    let place = Place::Here {
        notice: Some(notice),
    };
    assert_eq!(test.core.place(), place);
}

#[test]
fn a_device_that_never_answers_is_away() {
    let mut test = Test::reading('b');
    test.core.play_on(device('c'), false, 7);
    let line = call(&test.core.effects());
    test.core.called(test.now, line, Ok(()));
    test.wait(11);
    assert!(matches!(test.core.place(), Place::Here { notice: Some(_) }));
}

#[test]
fn a_button_goes_to_one_side_only() {
    let (mut test, _) = Test::joined('b');
    test.core.effects();
    test.core.press(Press::Skip);
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Pressed(Press::Skip)]);
    assert!(music(&effects).is_empty());

    test.core.play_here();
    test.core.effects();
    test.core.press(Press::Skip);
    let effects = test.core.effects();
    assert!(sent(&effects).is_empty());
    assert_eq!(music(&effects), ["skip"]);
}

#[test]
fn a_page_goes_to_both_devices() {
    let (mut test, _) = Test::joined('b');
    test.core.effects();
    test.core.read(shown('b', 200));
    let effects = test.core.effects();
    assert_eq!(sent(&effects).len(), 1);
    assert_eq!(music(&effects), ["shown 200"]);
    test.core.read(shown('d', 300));
    assert!(test.core.effects().is_empty(), "the book is not open");
}

#[test]
fn a_place_after_the_end_of_the_section_moves_to_the_end() {
    let (mut test, _) = Test::joined('b');
    test.core.effects();
    test.core.read(shown('b', 995));
    let place = Message::Shown {
        start: at(995),
        end: at(1_000),
    };
    assert_eq!(sent(&test.core.effects()), [place]);
}

#[test]
fn a_short_break_does_not_open_the_book_again() {
    let (mut test, line) = Test::joined('b');
    test.core.effects();
    test.core.broken(test.now, line);
    let again = call(&test.core.effects());
    test.core.read(shown('b', 200));
    test.core.called(test.now, again, Ok(()));
    let start = Message::Start {
        token: 7,
        manner: Manner::Again,
    };
    assert_eq!(sent(&test.core.effects()), [start]);
    test.core.heard(test.now, again, welcome(false, Some('b')));
    let effects = test.core.effects();
    let place = Message::Shown {
        start: at(200),
        end: at(210),
    };
    assert_eq!(sent(&effects), [place]);
    assert!(music(&effects).is_empty());
    // The end of the old connection is late.
    test.core.broken(test.now, line);
    assert!(matches!(
        test.core.place(),
        Place::There {
            is_connected: true,
            ..
        }
    ));
}

#[test]
fn another_book_opens_after_a_break() {
    let (mut test, line) = Test::joined('b');
    test.core.effects();
    test.core.broken(test.now, line);
    let again = call(&test.core.effects());
    test.core.read(opened('d'));
    test.core.called(test.now, again, Ok(()));
    test.core.effects();
    test.core.heard(test.now, again, welcome(false, Some('b')));
    assert_eq!(sent(&test.core.effects()), [open_message('d')]);
}

#[test]
fn a_lost_session_starts_nothing_here_until_the_person_asks() {
    let (mut test, line) = Test::joined('b');
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    test.core.changed(view(Status::Off, Some(book('b'))));
    test.core.broken(test.now, line);
    let mut again = call(&test.core.effects());
    let mut calls = 0;
    let mut heard = Vec::new();
    loop {
        test.core.called(test.now, again, Err(Trouble::Away));
        let effects = test.wait(3);
        heard.extend(music(&effects));
        let next = effects.iter().find_map(|effect| match effect {
            Effect::Call { line, .. } => Some(*line),
            _ => None,
        });
        match next {
            Some(line) => again = line,
            None => break,
        }
        calls += 1;
        assert!(calls < 20, "it calls for ever");
    }
    assert!(calls > 5);
    assert!(heard.is_empty(), "{heard:?}");
    let notice = Notice {
        device: device('c'),
        why: Why::Lost,
    };
    let place = Place::Here {
        notice: Some(notice),
    };
    assert_eq!(test.core.place(), place);
    assert_eq!(test.core.wake(), None);

    test.core.play_here();
    assert_eq!(music(&test.core.effects()), ["music true"]);
}

#[test]
fn a_silent_connection_is_a_broken_one() {
    let (mut test, line) = Test::joined('b');
    test.core.effects();
    let effects = test.wait(13);
    assert!(sent(&effects).contains(&Message::Alive));
    let hangs = |effect: &Effect| matches!(effect, Effect::Hang(own) if *own == line);
    assert!(effects.iter().any(hangs));
    call(&effects);
}

#[test]
fn a_final_answer_ends_the_calls() {
    for (end, why) in [
        (End::Taken, Why::Taken),
        (End::Unpaired, Why::Failed(Trouble::Unpaired)),
    ] {
        let (mut test, line) = Test::joined('b');
        test.core.effects();
        test.core.heard(test.now, line, Message::Over(end));
        test.core.broken(test.now, line);
        let effects = test.core.effects();
        assert!(!effects.iter().any(|one| matches!(one, Effect::Call { .. })));
        assert!(music(&effects).is_empty());
        let notice = Notice {
            device: device('c'),
            why,
        };
        let place = Place::Here {
            notice: Some(notice),
        };
        assert_eq!(test.core.place(), place);
        assert_eq!(test.core.wake(), None);
    }
}

#[test]
fn the_music_comes_back_when_the_person_asks() {
    let (mut test, line) = Test::joined('b');
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    test.core.effects();
    test.core.play_here();
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Leave]);
    assert_eq!(music(&effects), ["music true"]);
    assert_eq!(test.core.place(), Place::Here { notice: None });
}

#[test]
fn a_device_takes_a_free_computer_and_gives_it_back() {
    let mut test = Test::reading('d');
    test.core.changed(view(Status::Off, Some(book('d'))));
    let line = test.visited('a', 7, Manner::Asked);
    test.core.heard(test.now, line, open_message('b'));
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [welcome(true, None)]);
    assert_eq!(music(&effects), ["music false", "close", "open b"]);

    // The person of the computer goes on with their book, without music.
    test.core.read(shown('d', 300));
    assert!(test.core.effects().is_empty());

    test.core.heard(test.now, line, Message::Leave);
    let effects = test.core.effects();
    assert_eq!(
        music(&effects),
        ["music false", "close", "open d", "shown 300"]
    );
    assert_eq!(test.core.place(), Place::Here { notice: None });
}

#[test]
fn a_busy_computer_waits_for_the_word_of_the_person() {
    let mut test = Test::reading('d');
    test.visited('a', 7, Manner::Asked);
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Busy]);
    assert!(music(&effects).is_empty());
    test.visited('a', 8, Manner::Replace);
    assert_eq!(sent(&test.core.effects()), [welcome(true, None)]);
}

#[test]
fn two_readers_do_not_take_the_computer_from_each_other_alone() {
    let (mut test, first) = Test::serving();
    test.visited('e', 9, Manner::Asked);
    assert_eq!(sent(&test.core.effects()), [Message::Busy]);
    let second = test.visited('e', 10, Manner::Replace);
    let effects = test.core.effects();
    assert_eq!(
        sent(&effects),
        [Message::Over(End::Taken), welcome(true, None)]
    );
    assert_eq!(music(&effects), ["music false", "close"]);
    test.core.broken(test.now, first);
    // The first one calls again, because its connection broke before it got the last message.
    test.visited('a', 7, Manner::Again);
    assert_eq!(sent(&test.core.effects()), [Message::Unknown]);
    assert_eq!(
        test.core.place(),
        Place::Serving {
            device: device('e'),
            is_connected: true
        }
    );
    test.core.heard(test.now, second, open_message('b'));
    assert_eq!(music(&test.core.effects()), ["open b"]);
}

#[test]
fn an_app_that_started_again_gets_its_computer_without_a_question() {
    let (mut test, _) = Test::serving();
    test.visited('a', 8, Manner::Asked);
    let messages = sent(&test.core.effects());
    assert!(messages.contains(&welcome(true, None)), "{messages:?}");
}

#[test]
fn a_new_connection_takes_the_place_of_the_old_one() {
    let (mut test, old) = Test::serving();
    let new = test.visited('a', 7, Manner::Again);
    let effects = test.core.effects();
    assert!(music(&effects).is_empty());
    assert_eq!(sent(&effects)[0], welcome(false, Some('b')));
    test.core.broken(test.now, old);
    assert_eq!(
        test.core.place(),
        Place::Serving {
            device: device('a'),
            is_connected: true
        }
    );
    test.core
        .heard(test.now, old, Message::Pressed(Press::Skip));
    assert!(test.core.effects().is_empty());
    test.core
        .heard(test.now, new, Message::Pressed(Press::Skip));
    assert_eq!(music(&test.core.effects()), ["skip"]);
}

#[test]
fn the_track_ends_when_the_reader_does_not_come_back() {
    let (mut test, line) = Test::serving();
    test.core.changed(playing('b'));
    test.core.effects();
    test.core.broken(test.now, line);
    let effects = test.wait(29);
    assert!(music(&effects).is_empty());
    let effects = test.wait(2);
    assert_eq!(music(&effects), ["gone"]);
    assert!(matches!(test.core.place(), Place::Serving { .. }));
    // The track ended.
    test.plays('b');
    assert_eq!(music(&test.core.effects()), ["music false", "close"]);
    assert_eq!(test.core.place(), Place::Here { notice: None });
}

#[test]
fn a_lost_session_does_not_keep_the_computer_busy() {
    let (mut test, line) = Test::serving();
    test.core.changed(playing('b'));
    test.core.broken(test.now, line);
    test.wait(31);
    test.visited('e', 9, Manner::Asked);
    assert_eq!(sent(&test.core.effects()), [welcome(true, None)]);
}

#[test]
fn the_reader_sees_only_what_plays_for_its_book() {
    let (mut test, _) = Test::serving();
    test.core.changed(playing('d'));
    assert!(test.core.effects().is_empty());
    let mut named = playing('b');
    named.theme = Some("Alice".to_owned());
    test.core.changed(named);
    assert_eq!(
        sent(&test.core.effects()),
        [Message::Plays(Box::new(playing('b')))]
    );
}

#[test]
fn a_device_without_trust_loses_the_music_at_once() {
    let (mut test, _) = Test::serving();
    test.core.removed(&device('a'));
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Over(End::Unpaired)]);
    assert_eq!(music(&effects), ["music false", "close"]);
    assert_eq!(test.core.place(), Place::Here { notice: None });
}

#[test]
fn a_message_that_makes_no_sense_ends_the_session() {
    let (mut test, line) = Test::serving();
    let outside = Message::Shown {
        start: at(100),
        end: at(5_000),
    };
    test.core.heard(test.now, line, outside);
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Over(End::Failed)]);
    assert_eq!(music(&effects), ["music false", "close"]);
}

#[test]
fn a_device_that_says_nothing_loses_its_connection() {
    let mut test = Test::new();
    let line = test.core.visit(test.now, device('a'));
    let effects = test.wait(11);
    assert!(matches!(effects[..], [Effect::Hang(own)] if own == line));
}

#[test]
fn the_reader_keeps_its_own_choices_in_the_view() {
    let (mut test, line) = Test::joined('b');
    let mut own = view(Status::Off, Some(book('b')));
    if let Some(book) = &mut own.book {
        book.lyrics = true;
        book.revision = 5;
    }
    own.volume = 0.1;
    test.core.changed(own);
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    let (shown, _) = test.core.player();
    assert!(matches!(shown.status, Status::Playing(_)));
    assert!((shown.volume - 0.7).abs() < f32::EPSILON);
    let book = shown.book.unwrap();
    assert!(book.lyrics);
    assert_eq!(book.revision, 5);
}

#[test]
fn a_new_choice_travels_at_once() {
    let (mut test, _) = Test::joined('b');
    test.core.effects();
    test.core.choose(&book('b'));
    let effects = test.core.effects();
    assert!(matches!(
        &effects[..],
        [Effect::Choices(_), Effect::Exchange(_)]
    ));

    let (mut test, _) = Test::serving();
    let merged = Merged {
        books: [book('b'), book('d')].into(),
        ..Merged::default()
    };
    test.core.merged(&merged);
    let effects = test.core.effects();
    assert!(matches!(&effects[..], [Effect::Choices(own)] if *own == book('b')));
}

#[test]
fn the_last_word_reaches_a_device_that_was_away() {
    let (mut test, line) = Test::joined('b');
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    test.core.effects();
    test.core.broken(test.now, line);
    let first = call(&test.core.effects());
    test.core.play_here();
    assert_eq!(music(&test.core.effects()), ["music true"]);
    assert_eq!(test.core.place(), Place::Here { notice: None });

    test.core.called(test.now, first, Err(Trouble::Away));
    let again = call(&test.wait(3));
    test.core.called(test.now, again, Ok(()));
    let start = Message::Start {
        token: 7,
        manner: Manner::Again,
    };
    assert_eq!(sent(&test.core.effects()), [start]);
    test.core.heard(test.now, again, welcome(false, Some('b')));
    let effects = test.core.effects();
    assert_eq!(sent(&effects), [Message::Leave]);
    assert!(music(&effects).is_empty());
    assert_eq!(test.core.wake(), None);
}

#[test]
fn a_device_that_stays_away_does_not_get_calls_for_ever() {
    let (mut test, line) = Test::joined('b');
    test.core.broken(test.now, line);
    test.core.play_here();
    let mut line = call(&test.core.effects());
    for _ in 0..30 {
        test.core.called(test.now, line, Err(Trouble::Away));
        let Some(next) = test.wait(3).iter().find_map(|effect| match effect {
            Effect::Call { line, .. } => Some(*line),
            _ => None,
        }) else {
            break;
        };
        line = next;
    }
    assert_eq!(test.core.wake(), None);
}

/// Accepts the call of the test and says what the other device gets.
fn accept(test: &mut Test) -> Vec<Message> {
    let line = call(&test.core.effects());
    test.core.called(test.now, line, Ok(()));
    test.core.effects();
    test.core.heard(test.now, line, welcome(true, None));
    sent(&test.core.effects())
}

#[test]
fn music_that_played_elsewhere_goes_on_after_a_second_try() {
    let (mut test, line) = Test::joined('b');
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    test.core.changed(view(Status::Off, Some(book('b'))));
    test.core.play_on(device('e'), false, 8);
    let next = call(&test.core.effects());
    test.core.called(test.now, next, Ok(()));
    test.core.heard(test.now, next, Message::Busy);
    test.core.effects();

    test.core.play_on(device('e'), true, 9);
    assert!(accept(&mut test).contains(&Message::Pressed(Press::Music(true))));
}

#[test]
fn music_that_was_off_stays_off_after_a_second_try() {
    let (mut test, line) = Test::joined('b');
    let off = view(Status::Off, Some(book('b')));
    test.core
        .heard(test.now, line, Message::Plays(Box::new(off.clone())));
    test.core.changed(off);
    test.core.broken(test.now, line);
    test.core.effects();
    test.wait(40);
    test.core.play_on(device('c'), false, 8);
    assert!(!accept(&mut test).contains(&Message::Pressed(Press::Music(true))));
}

#[test]
fn music_that_played_elsewhere_comes_back_before_the_next_device_answers() {
    let (mut test, line) = Test::joined('b');
    test.core
        .heard(test.now, line, Message::Plays(Box::new(playing('b'))));
    test.core.changed(view(Status::Off, Some(book('b'))));
    test.core.play_on(device('e'), false, 8);
    test.core.effects();
    test.core.play_here();
    assert_eq!(music(&test.core.effects()), ["music true"]);
}

#[test]
fn a_notice_goes_away_when_the_person_read_it() {
    let (mut test, line) = Test::joined('b');
    test.core.heard(test.now, line, Message::Over(End::Taken));
    test.core.effects();
    test.core.dismiss();
    assert_eq!(test.core.place(), Place::Here { notice: None });
    assert!(test.core.effects().is_empty());
}

#[test]
fn a_volume_that_makes_no_sense_ends_the_session() {
    let (mut test, line) = Test::joined('b');
    let loud = View {
        volume: 9.0,
        ..playing('b')
    };
    test.core
        .heard(test.now, line, Message::Plays(Box::new(loud)));
    let why = Why::Failed(Trouble::Failed);
    assert!(matches!(test.core.place(), Place::Here { notice: Some(notice) } if notice.why == why));
}
