//! Follows the reading: which page counts, how fast the person reads and where they are now.

use std::time::Duration;

use readsonance_book::Locator;

use crate::Config;
use readsonance_scenes::Place;

/// A move this short says nothing about the speed.
const LEAST_MEASURE: u64 = 300;
/// More screens than this between two places are a jump.
const JUMP_SCREENS: u64 = 2;

/// The lengths of the sections, which turn a place into a distance from the start of the book.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Extent {
    /// Characters before each section, and then the length of the book.
    starts: Vec<u64>,
}

impl Extent {
    pub fn new(sections: &[u32]) -> Self {
        let mut starts = vec![0];
        let mut total = 0;
        for length in sections {
            total += u64::from(*length);
            starts.push(total);
        }
        Self { starts }
    }

    /// Characters of the book.
    pub fn length(&self) -> u64 {
        self.starts.last().copied().unwrap_or(0)
    }

    /// Characters of the book before a place. A place outside of the book moves to its end.
    pub fn at(&self, place: Locator) -> u64 {
        self.of((place.section, place.offset))
    }

    /// The same, for a section and an offset.
    pub fn of(&self, (section, offset): Place) -> u64 {
        let section = usize::try_from(section).unwrap_or(usize::MAX);
        match (
            self.starts.get(section),
            self.starts.get(section.saturating_add(1)),
        ) {
            (Some(start), Some(end)) => (start + u64::from(offset)).min(*end),
            _ => self.length(),
        }
    }

    /// The section and the offset of a character of the book.
    pub fn place(&self, point: u64) -> Place {
        let section = self
            .starts
            .partition_point(|start| *start <= point)
            .saturating_sub(1);
        let offset = point.saturating_sub(self.starts.get(section).copied().unwrap_or(0));
        let narrow = |number: u64| u32::try_from(number).unwrap_or(u32::MAX);
        (narrow(section as u64), narrow(offset))
    }
}

/// The part of the book on the screen, in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Screen {
    pub start: u64,
    pub end: u64,
}

impl Screen {
    fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }

    fn length(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Whether the person came here by reading on, and not by a jump or a step back.
    fn continues(self, before: Self) -> bool {
        let screens = before.length().max(self.length()).max(1);
        self.start >= before.start
            && self.start.saturating_sub(before.end) <= screens * JUMP_SCREENS
    }
}

/// The screen that counts.
#[derive(Clone, Copy, Debug)]
struct Settled {
    screen: Screen,
    /// Where the person was at `since`.
    point: u64,
    since: Duration,
}

/// A screen that does not count yet.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    /// Where the wait started. Small moves near it do not start the wait again.
    first: Screen,
    screen: Screen,
    since: Duration,
    settles: Duration,
}

/// What is known about the reading of one book.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
    settled: Option<Settled>,
    waiting: Option<Waiting>,
    /// Characters per second.
    pace: f32,
    /// Where and when the measure of the speed started.
    measure: Option<(u64, Duration)>,
    /// The last time that the screen changed.
    moved: Option<(Screen, Duration)>,
    /// Nobody reads until the screen is shown again.
    is_gone: bool,
}

impl Reading {
    pub fn new(config: &Config) -> Self {
        Self {
            settled: None,
            waiting: None,
            pace: config.pace,
            measure: None,
            moved: None,
            is_gone: false,
        }
    }

    /// The same person opens another book, so the speed stays.
    pub fn restart(&mut self) {
        self.settled = None;
        self.waiting = None;
        self.measure = None;
        self.moved = None;
        self.is_gone = false;
    }

    /// The device of the person does not answer, so nobody knows whether they read.
    pub fn leave(&mut self) {
        self.is_gone = true;
        // The time without them says nothing about their speed.
        self.measure = None;
    }

    #[cfg(test)]
    pub fn pace(&self) -> f32 {
        self.pace
    }

    /// The screen shows another part of the book.
    pub fn show(&mut self, screen: Screen, now: Duration, config: &Config) {
        if std::mem::take(&mut self.is_gone) {
            self.touch(now);
        }
        if self.moved.is_some_and(|(last, _)| last == screen) {
            return;
        }
        self.moved = Some((screen, now));
        if let Some(settled) = self.settled
            && settled.screen.overlaps(screen)
        {
            self.waiting = None;
            let point = self.point(now).unwrap_or(screen.start);
            self.settle(screen, point.clamp(screen.start, screen.end), now, config);
            return;
        }
        if let Some(waiting) = &mut self.waiting
            && waiting.first.overlaps(screen)
        {
            waiting.screen = screen;
            return;
        }
        let is_jump = self
            .settled
            .is_some_and(|settled| !screen.continues(settled.screen));
        self.waiting = Some(Waiting {
            first: screen,
            screen,
            since: now,
            settles: now
                + if is_jump {
                    config.settle_after_jump
                } else {
                    config.settle
                },
        });
    }

    /// Lets the screen count when it was shown for long enough.
    pub fn advance(&mut self, now: Duration, config: &Config) {
        if let Some(waiting) = self.waiting
            && waiting.settles <= now
        {
            self.waiting = None;
            self.settle(waiting.screen, waiting.screen.start, waiting.since, config);
        }
    }

    fn settle(&mut self, screen: Screen, point: u64, since: Duration, config: &Config) {
        let continues = self
            .settled
            .is_some_and(|settled| screen.continues(settled.screen));
        match self.measure {
            Some((from, start)) if continues => {
                let characters = screen.start.saturating_sub(from);
                if characters >= LEAST_MEASURE {
                    let found = characters as f32 / since.saturating_sub(start).as_secs_f32();
                    let (slowest, fastest) = config.pace_range;
                    if (slowest..=fastest).contains(&found) {
                        self.pace += (found - self.pace) * config.pace_change;
                    }
                    self.measure = Some((screen.start, since));
                }
            }
            _ => self.measure = Some((screen.start, since)),
        }
        self.settled = Some(Settled {
            screen,
            point,
            since,
        });
    }

    /// Where the person reads now: it moves with their speed, but never leaves the screen.
    pub fn point(&self, now: Duration) -> Option<u64> {
        let settled = self.settled?;
        let read = now.saturating_sub(settled.since).as_secs_f32() * self.pace;
        Some((settled.point + read as u64).min(settled.screen.end.saturating_sub(1)))
    }

    /// When the person arrives at a place that is on the screen.
    pub fn arrival(&self, place: u64) -> Option<Duration> {
        let settled = self.settled?;
        let distance = place.checked_sub(settled.point)?;
        // One character more, so that rounding never leaves the point before the place.
        let seconds = (distance + 1) as f32 / self.pace;
        (place < settled.screen.end).then(|| settled.since + Duration::from_secs_f32(seconds))
    }

    /// When the waiting screen counts.
    pub fn settles(&self) -> Option<Duration> {
        self.waiting.map(|waiting| waiting.settles)
    }

    /// Whether the person is gone, or nobody moved the book for a long time.
    pub fn is_idle(&self, now: Duration, config: &Config) -> bool {
        let is_old = self
            .moved
            .is_some_and(|(_, moved)| now.saturating_sub(moved) >= config.idle);
        self.is_gone || is_old
    }

    /// The person did something else in the app, so somebody is there.
    pub fn touch(&mut self, now: Duration) {
        self.is_gone = false;
        if let Some((_, moved)) = &mut self.moved {
            *moved = now;
        }
    }

    /// The time that it takes to read some characters.
    pub fn time_for(&self, characters: u64) -> Duration {
        Duration::from_secs_f32(characters as f32 / self.pace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: u64 = 1000;

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn page(number: u64) -> Screen {
        Screen {
            start: number * PAGE,
            end: (number + 1) * PAGE,
        }
    }

    struct Reader {
        reading: Reading,
        config: Config,
    }

    impl Reader {
        fn new() -> Self {
            let config = Config::default();
            Self {
                reading: Reading::new(&config),
                config,
            }
        }

        fn show(&mut self, screen: Screen, at: u64) {
            self.reading.advance(seconds(at), &self.config);
            self.reading.show(screen, seconds(at), &self.config);
        }

        fn point(&mut self, at: u64) -> Option<u64> {
            self.reading.advance(seconds(at), &self.config);
            self.reading.point(seconds(at))
        }
    }

    #[test]
    fn a_place_becomes_a_distance_from_the_start_of_the_book() {
        let extent = Extent::new(&[100, 0, 50]);
        let at = |section, offset| {
            extent.at(Locator {
                section,
                offset,
                context: 0,
            })
        };
        assert_eq!((at(0, 7), at(1, 0), at(2, 20)), (7, 100, 120));
        assert_eq!((at(0, 900), at(2, 900), at(9, 0)), (100, 150, 150));
        assert_eq!(extent.place(7), (0, 7));
        assert_eq!((extent.place(100), extent.place(120)), ((2, 0), (2, 20)));
    }

    #[test]
    fn a_page_counts_after_four_seconds_and_fast_turns_do_not() {
        let mut reader = Reader::new();
        reader.show(page(0), 0);
        assert_eq!(reader.point(3), None);
        assert!(reader.point(4).is_some());
        for turn in 1..4 {
            reader.show(page(turn), 60 + turn);
        }
        assert!(reader.point(66).unwrap() < PAGE);
        assert!(reader.point(67).unwrap() >= 3 * PAGE);
    }

    #[test]
    fn a_step_back_or_a_jump_needs_more_time() {
        let mut reader = Reader::new();
        reader.show(page(10), 0);
        reader.show(page(9), 60);
        assert!(reader.point(89).unwrap() >= 10 * PAGE);
        assert!(reader.point(90).unwrap() < 10 * PAGE);
        reader.show(page(40), 120);
        assert!(reader.point(149).unwrap() < 10 * PAGE);
        assert!(reader.point(150).unwrap() >= 40 * PAGE);
    }

    #[test]
    fn a_slow_scroll_always_counts() {
        let mut reader = Reader::new();
        for step in 0..100 {
            let start = step * 40;
            reader.show(
                Screen {
                    start,
                    end: start + PAGE,
                },
                step * 2,
            );
        }
        assert!(reader.point(200).unwrap() >= 99 * 40);
        assert!((reader.reading.pace() - 20.0).abs() < 1.5);
    }

    #[test]
    fn the_point_moves_with_the_speed_and_stays_on_the_page() {
        let mut reader = Reader::new();
        reader.show(page(0), 0);
        assert_eq!(reader.point(10), Some(180));
        assert_eq!(reader.point(500), Some(PAGE - 1));
        let arrival = reader.reading.arrival(360).unwrap();
        assert!(reader.reading.point(arrival).unwrap() >= 360);
        assert_eq!(reader.reading.arrival(PAGE), None);
    }

    #[test]
    fn the_speed_follows_the_person_and_ignores_a_long_break() {
        let mut reader = Reader::new();
        for turn in 0..40 {
            reader.show(page(turn), turn * 25);
        }
        reader.point(1000);
        assert!(
            (reader.reading.pace() - 40.0).abs() < 1.0,
            "{}",
            reader.reading.pace()
        );
        reader.show(page(40), 5000);
        reader.point(5010);
        assert!((reader.reading.pace() - 40.0).abs() < 1.0);
    }

    #[test]
    fn nobody_reads_after_ten_minutes_on_one_page() {
        let mut reader = Reader::new();
        reader.show(page(0), 0);
        reader.show(page(0), 300);
        let idle = |reader: &Reader, at| reader.reading.is_idle(seconds(at), &reader.config);
        assert!(!idle(&reader, 599));
        assert!(idle(&reader, 600));
        reader.show(page(1), 700);
        assert!(!idle(&reader, 701));
    }
}
