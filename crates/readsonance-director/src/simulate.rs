//! Simulated people who read with music, to see what the director does in some hours of reading.
//!
//! The clock and the player are false, so many hours take a moment.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_music::catalog::TrackId;
use readsonance_music::vocabulary::Tags;
use readsonance_scenes::{Character, CueSheet};

use crate::choice::{self, Moment};
use crate::reading::Extent;
use crate::{
    Change, Command, Config, Director, Event, PlayId, Reason, Signal, Silence, Sound, SourceKind,
    Status, Theme, Track,
};

/// Counted characters on one screen.
const SCREEN: u64 = 1500;
/// Time from the command until the track sounds.
const START_DELAY: Duration = Duration::from_secs(2);

/// How well a track fits a scene, as the director sees it, from -1 to 1.
pub fn rank(scene: &Tags, track: &Tags, config: &Config) -> f32 {
    let moment = Moment {
        scene,
        next: None,
        peak: None,
        theme: None,
    };
    choice::rank(&moment, track, config).0
}

/// How a person reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habit {
    /// Turns the page at the usual speed.
    Steady,
    /// Reads twice as fast.
    Fast,
    /// Often goes back one or some pages.
    Back,
    /// Leaves the book open for one hour.
    Leaves,
    /// Jumps to other places, and sometimes stays there.
    Jumps,
}

impl Habit {
    /// Every habit.
    pub const ALL: [Self; 5] = [
        Self::Steady,
        Self::Fast,
        Self::Back,
        Self::Leaves,
        Self::Jumps,
    ];
}

/// The book and the music of a simulation.
#[derive(Clone, Debug)]
pub struct Simulation {
    /// Rules of the director.
    pub config: Config,
    /// Lengths of the sections, in counted characters.
    pub sections: Vec<u32>,
    /// The scenes.
    pub sheet: CueSheet,
    /// The characters, the most important first.
    pub characters: Vec<Character>,
    /// Every track.
    pub tracks: Vec<Track>,
    /// Changes the order of equal tracks.
    pub seed: u64,
}

/// What happened in a simulation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// How long it took.
    pub time: Duration,
    /// Tracks that changed because the scene changed.
    pub scene_changes: u32,
    /// Tracks that started because there was none, or the one before ended.
    pub continuations: u32,
    /// Different tracks.
    pub tracks: usize,
    /// Tracks that played again before they rested.
    pub repeats: u32,
    /// Repeats without the reason that nothing else fits, a loop or a lock.
    pub needless_repeats: u32,
    /// Plays without any reason.
    pub unexplained: u32,
    /// Time without music while the person reads.
    pub silence: Duration,
    /// Time without music while nobody reads.
    pub idle: Duration,
    /// The longest time without music while the person reads.
    pub longest_silence: Duration,
    /// Time with music.
    pub music: Duration,
    /// The part of it with a track that belongs to a theme.
    pub themed: Duration,
    /// Plays because of a theme.
    pub theme_starts: u32,
    /// Themes that started again before they rested.
    pub hasty_themes: u32,
    /// Different characters whose theme started.
    pub heard_characters: usize,
}

impl Report {
    /// How many times something happened in each hour of reading.
    pub fn per_hour(&self, count: u32) -> f32 {
        f64::from(count) as f32 / (self.reading().as_secs_f32() / 3600.0).max(f32::MIN_POSITIVE)
    }

    /// The part of the reading time without music.
    pub fn silent_share(&self) -> f32 {
        self.silence.as_secs_f32() / self.reading().as_secs_f32().max(f32::MIN_POSITIVE)
    }

    /// The part of the music that belongs to a theme.
    pub fn themed_share(&self) -> f32 {
        self.themed.as_secs_f32() / self.music.as_secs_f32().max(f32::MIN_POSITIVE)
    }

    fn reading(&self) -> Duration {
        self.time.saturating_sub(self.idle)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:.1} h, scene changes/h {:.1}, continuations/h {:.1}, tracks {}, repeats {} \
             ({} needless), without music {:.1} % (longest {} s), nobody reads {} min, \
             themes/h {:.1} of {} characters, {:.0} % of the music ({} hasty)",
            self.time.as_secs_f32() / 3600.0,
            self.per_hour(self.scene_changes),
            self.per_hour(self.continuations),
            self.tracks,
            self.repeats,
            self.needless_repeats,
            self.silent_share() * 100.0,
            self.longest_silence.as_secs(),
            self.idle.as_secs() / 60,
            self.per_hour(self.theme_starts),
            self.heard_characters,
            self.themed_share() * 100.0,
            self.hasty_themes,
        )
    }
}

/// The false player: it plays one track, always.
struct Player {
    play: PlayId,
    sounds: Duration,
    ends: Duration,
}

impl Simulation {
    /// Reads from the first scene for some time, or until the book ends.
    pub fn run(&self, habit: Habit, length: Duration) -> Report {
        let extent = Extent::new(&self.sections);
        let start = self
            .sheet
            .scenes
            .first()
            .map_or(0, |scene| extent.at(scene.start));
        let end = extent.length();
        let moves = moves(habit, &self.config, start, end, length, self.seed);
        let mut director = Director::new(self.config.clone(), self.seed, BTreeMap::new());
        let lengths: BTreeMap<&TrackId, Option<Duration>> = self
            .tracks
            .iter()
            .map(|track| (&track.id, track.length))
            .collect();
        let mut run = Run {
            report: Report::default(),
            heard: BTreeMap::new(),
            tracks: BTreeSet::new(),
            player: None,
            silent_since: Some(Duration::ZERO),
            config: &self.config,
            characters: BTreeSet::new(),
            lengths,
        };
        let mut now = Duration::ZERO;
        for event in self.opening().into_iter().chain([Event::Music(true)]) {
            let commands = director.handle(now, event);
            run.obey(commands, now, &director);
        }
        let mut moves = moves.into_iter().peekable();
        loop {
            let (sounds, ends) = run.player.as_ref().map_or((None, None), |player| {
                (
                    (player.sounds > now).then_some(player.sounds),
                    Some(player.ends),
                )
            });
            let next_move = moves.peek().map(|(time, _)| *time);
            let wake = director.wake(now);
            let Some(next) = [sounds, ends, next_move, wake].into_iter().flatten().min() else {
                break;
            };
            if next > length {
                break;
            }
            run.pass(now, next, &director);
            now = next;
            let commands = if next_move == Some(now)
                && let Some((_, place)) = moves.next()
            {
                director.handle(
                    now,
                    Event::Shown {
                        start: self.locate(place),
                        end: self.locate((place + SCREEN).min(end)),
                    },
                )
            } else if let Some(player) = &run.player
                && player.sounds == now
            {
                director.handle(now, Event::Player(player.play, Signal::Sounding))
            } else if let Some(player) = run.player.take_if(|player| player.ends == now) {
                director.handle(now, Event::Player(player.play, Signal::Ended))
            } else {
                director.tick(now)
            };
            run.obey(commands, now, &director);
            if moves.peek().is_none() {
                break;
            }
        }
        run.report.time = now;
        run.report.tracks = run.tracks.len();
        run.report.heard_characters = run.characters.len();
        run.report
    }

    /// The themes that the characters get.
    pub fn themes(&self) -> Vec<Theme> {
        let mut director = Director::new(self.config.clone(), self.seed, BTreeMap::new());
        for event in self.opening() {
            director.handle(Duration::ZERO, event);
        }
        director.themes().to_vec()
    }

    /// What happens when the book opens.
    fn opening(&self) -> [Event; 5] {
        [
            Event::Tracks(self.tracks.clone()),
            Event::Players([SourceKind::Files, SourceKind::Youtube].into()),
            Event::Opened(self.sections.clone()),
            Event::Cues {
                sheet: self.sheet.clone(),
                complete: true,
            },
            Event::Characters(self.characters.clone()),
        ]
    }

    /// The place of a character of the book.
    fn locate(&self, mut character: u64) -> Locator {
        for (section, length) in self.sections.iter().enumerate() {
            let length = u64::from(*length);
            if character < length || section + 1 == self.sections.len() {
                return Locator {
                    section: u32::try_from(section).unwrap_or(u32::MAX),
                    offset: u32::try_from(character).unwrap_or(u32::MAX),
                    context: 0,
                };
            }
            character -= length;
        }
        Locator {
            section: 0,
            offset: 0,
            context: 0,
        }
    }
}

/// What a run remembers.
struct Run<'a> {
    report: Report,
    heard: BTreeMap<TrackId, Duration>,
    tracks: BTreeSet<TrackId>,
    player: Option<Player>,
    silent_since: Option<Duration>,
    config: &'a Config,
    characters: BTreeSet<usize>,
    lengths: BTreeMap<&'a TrackId, Option<Duration>>,
}

impl Run<'_> {
    /// Adds the time until the next event to what the director shows.
    fn pass(&mut self, now: Duration, next: Duration, director: &Director) {
        let time = next - now;
        match director.status() {
            Status::Waiting {
                silence: Silence::Idle,
            } => {
                self.report.idle += time;
                self.silent_since = None;
            }
            Status::Playing(play) | Status::Planned(play) if play.sound == Sound::Sounding => {
                self.report.music += time;
                if director.theme_of(&play.track).is_some() {
                    self.report.themed += time;
                }
                self.heard.insert(play.track, next);
                self.silent_since = None;
            }
            _ => {
                self.report.silence += time;
                let since = *self.silent_since.get_or_insert(now);
                self.report.longest_silence = self.report.longest_silence.max(next - since);
            }
        }
    }

    fn explain(&mut self, track: &TrackId, reasons: &[Reason], now: Duration, director: &Director) {
        self.report.unexplained += u32::from(reasons.is_empty());
        let is_recent = |track: &TrackId, rest: Duration| {
            self.heard
                .get(track)
                .is_some_and(|heard| now - *heard < rest)
        };
        let is_repeat = is_recent(track, self.config.rest);
        let has_cause = reasons.iter().any(|reason| {
            matches!(
                reason,
                Reason::OnlyThisFits
                    | Reason::Loop
                    | Reason::SceneLock
                    | Reason::BookLock
                    | Reason::Theme(_)
            )
        });
        self.report.repeats += u32::from(is_repeat);
        self.report.needless_repeats += u32::from(is_repeat && !has_cause);
        // A loop goes on, so it is not a start.
        if let Some(theme) = director.theme_of(track)
            && !reasons.contains(&Reason::Loop)
        {
            let mut family = theme.tracks.iter();
            let is_hasty = family.any(|track| is_recent(track, self.config.theme_rest));
            self.report.hasty_themes += u32::from(is_hasty);
            if reasons
                .iter()
                .any(|reason| matches!(reason, Reason::Theme(_)))
            {
                self.report.theme_starts += 1;
                self.characters.insert(theme.character);
            }
        }
    }

    fn obey(&mut self, commands: Vec<Command>, now: Duration, director: &Director) {
        for command in commands {
            match command {
                Command::Play {
                    play,
                    track,
                    from,
                    change,
                    ..
                } => {
                    match change {
                        Change::Scene => self.report.scene_changes += 1,
                        Change::Continuation | Change::Person => self.report.continuations += 1,
                    }
                    let length = self.lengths.get(&track).copied().flatten();
                    let sounds = now + START_DELAY;
                    self.player = Some(Player {
                        play,
                        sounds,
                        ends: sounds
                            + length
                                .unwrap_or(self.config.usual_length)
                                .saturating_sub(from),
                    });
                    if let Status::Playing(playing) = director.status() {
                        self.explain(&track, &playing.reasons, now, director);
                    }
                    self.tracks.insert(track);
                }
                Command::Stop(_) | Command::Pause(_) => self.player = None,
                Command::Resume(_) => {}
            }
        }
    }
}

/// When the person moves, and the first character of the screen after it.
fn moves(
    habit: Habit,
    config: &Config,
    start: u64,
    end: u64,
    length: Duration,
    seed: u64,
) -> Vec<(Duration, u64)> {
    let pace = config.pace * if habit == Habit::Fast { 2.0 } else { 1.0 };
    let page = Duration::from_secs_f32(SCREEN as f32 / pace);
    let look = Duration::from_secs(8);
    let mut draw = seed | 1;
    let mut found = Vec::new();
    let (mut now, mut place, mut turns) = (Duration::ZERO, start, 0_u32);
    while now < length && place < end {
        found.push((now, place));
        turns += 1;
        match habit {
            Habit::Back if turns.is_multiple_of(9) => {
                // Reads the last three pages again.
                now += page;
                place = place.saturating_sub(3 * SCREEN).max(start);
                continue;
            }
            Habit::Back if turns.is_multiple_of(4) => {
                found.push((now + look, place.saturating_sub(SCREEN).max(start)));
                found.push((now + look * 2, place));
                now += look * 2;
            }
            Habit::Leaves if turns == 30 => now += Duration::from_hours(1),
            Habit::Jumps if turns.is_multiple_of(8) => {
                // A simple generator is enough to visit many places.
                draw = draw
                    .wrapping_mul(0x5851_F42D_4C95_7F2D)
                    .wrapping_add(0x1405_7B7E_F767_814F);
                let target = start + (draw >> 16) % (end - start).max(1);
                found.push((now + look, target));
                now += look * 2;
                if turns.is_multiple_of(16) {
                    place = target;
                    continue;
                }
                found.push((now, place));
            }
            _ => {}
        }
        now += page;
        place += SCREEN;
    }
    found
}

#[cfg(test)]
mod tests {
    use readsonance_scenes::Scene;

    use readsonance_music::vocabulary::Vocals;

    use super::*;
    use crate::{FileId, Source};

    const BATTLE: &str =
        r#"{"mood":-0.5,"energy":0.9,"tension":0.9,"functions":{"combat":1,"danger":0.5}}"#;
    const REST: &str = r#"{"mood":0.7,"energy":0.1,"tension":0.05,"functions":{"rest":1}}"#;
    const GRIEF: &str = r#"{"mood":-0.9,"energy":0.1,"tension":0.4,"functions":{"grief":1}}"#;

    fn tags(text: &str) -> Tags {
        serde_json::from_str(text).unwrap()
    }

    fn place(offset: u32) -> Locator {
        Locator {
            section: 0,
            offset,
            context: 0,
        }
    }

    /// A book of one section with a scene for each pair of minutes and tags.
    fn book(scenes: &[(u32, &str)], tracks: Vec<Track>) -> Simulation {
        let config = Config::default();
        let (mut start, mut found) = (0, Vec::new());
        for (minutes, text) in scenes {
            let end = start + (minutes * 60) * config.pace as u32;
            found.push(Scene {
                start: place(start),
                end: place(end),
                words: 1,
                peak: None,
                tags: tags(text),
            });
            start = end;
        }
        Simulation {
            config,
            sections: vec![start],
            sheet: CueSheet {
                method: 1,
                scenes: found,
            },
            characters: Vec::new(),
            tracks,
            seed: 7,
        }
    }

    fn tracks(name: char, count: i64, text: &str) -> Vec<Track> {
        (0..count)
            .map(|number| Track {
                id: format!("{name}{number:011}").try_into().unwrap(),
                sources: [Source::File(FileId(
                    i64::from(u32::from(name)) * 1000 + number,
                ))]
                .into(),
                tags: tags(text),
                vocals: Some(Vocals::None),
                style: None,
                soundtrack: None,
                is_loop: false,
                length: Some(Duration::from_mins(3)),
                peak: None,
            })
            .collect()
    }

    #[test]
    fn a_long_scene_with_five_tracks_that_fit_is_never_silent() {
        let mut all = tracks('a', 5, BATTLE);
        all.extend(tracks('b', 40, REST));
        let report = book(&[(40, BATTLE)], all).run(Habit::Steady, Duration::from_mins(39));
        println!("hard case: {report}");
        assert_eq!(report.tracks, 5);
        assert!(report.repeats >= 6, "{report}");
        assert!(report.longest_silence <= Duration::from_secs(6), "{report}");
        assert_eq!(report.needless_repeats + report.unexplained, 0);
    }

    #[test]
    fn every_reader_gets_calm_music_with_reasons() {
        let scenes: Vec<(u32, &str)> = [(12, BATTLE), (9, REST), (15, GRIEF), (4, REST)]
            .into_iter()
            .cycle()
            .take(24)
            .collect();
        let all = [("a", BATTLE), ("b", REST), ("c", GRIEF)]
            .into_iter()
            .flat_map(|(name, text)| tracks(name.chars().next().unwrap(), 30, text))
            .collect();
        let book = book(&scenes, all);
        for habit in Habit::ALL {
            let report = book.run(habit, Duration::from_hours(3));
            println!("{habit:?}: {report}");
            assert_eq!(report.unexplained + report.needless_repeats, 0, "{habit:?}");
            // Before a scene of another kind there can be a short silence, because no track fits both.
            assert!(report.silent_share() < 0.06, "{habit:?}: {report}");
            let most_changes = if habit == Habit::Fast { 18.0 } else { 12.0 };
            assert!(report.per_hour(report.scene_changes) <= most_changes);
        }
    }

    #[test]
    fn the_music_ends_when_nobody_reads_and_comes_back() {
        let all = tracks('a', 40, BATTLE);
        let report = book(&[(400, BATTLE)], all).run(Habit::Leaves, Duration::from_hours(3));
        let idle = report.idle.as_secs() / 60;
        assert!((45..=52).contains(&idle), "{report}");
        assert!(report.time > Duration::from_mins(170), "{report}");
    }
}
