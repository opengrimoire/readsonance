use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::Weights;

/// The numbers behind the rules of the director.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// How much each part of the tags counts.
    pub weights: Weights,
    /// Weight of the doubt about a track. With more doubt, a track with few tags ranks lower.
    pub doubt: f32,
    /// A track below this rank does not fit.
    pub least_rank: f32,
    /// A track below this rank clashes with the scene.
    pub clash_rank: f32,
    /// Tracks this near to the best one are equally good, and the one heard longest ago plays.
    pub near_best: f32,
    /// Added to the rank of a track of the soundtrack that just played.
    pub same_soundtrack: f32,
    /// Added to the rank of a track with a file.
    pub local_file: f32,
    /// Added to the rank of a track whose peak arrives with the peak of the scene.
    pub peak_in_time: f32,
    /// How far apart the two peaks can be.
    pub peak_distance: Duration,
    /// The largest part of a track that can be left out, so that its peak arrives in time.
    pub most_skipped: f32,
    /// The app never chooses a shorter track, such as a jingle, unless it was made to repeat.
    pub least_length: Duration,
    /// How long a track sounds before a scene change.
    pub least_play: Duration,
    /// How long before a scene its music can start, when nothing plays.
    pub early: Duration,
    /// How long a track can repeat itself without a pause.
    pub longest_loop: Duration,
    /// How long a track rests after it was heard.
    pub rest: Duration,
    /// Added to the rank of a track of the theme of the character who leads the scene.
    pub theme: f32,
    /// How long a theme rests after it was heard.
    pub theme_rest: Duration,
    /// The largest part of the music that themes can be.
    pub theme_share: f32,
    /// The most characters with a theme.
    pub most_themes: usize,
    /// The least and the most tracks of a theme that the app suggests.
    pub theme_tracks: (usize, usize),
    /// How many tracks most scenes keep when a suggested theme takes some.
    pub theme_spare: usize,
    /// How much it costs a theme to sound like another one.
    pub theme_alike: f32,
    /// The length of a track that has no known length.
    pub usual_length: Duration,
    /// How long a page is shown before it counts.
    pub settle: Duration,
    /// How long the page is shown after a jump or a step back, because the person often returns.
    pub settle_after_jump: Duration,
    /// Without a move for this long, nobody reads.
    pub idle: Duration,
    /// How long a player can take to start a track.
    pub start_limit: Duration,
    /// Failures in a row of one kind of source before it is left alone.
    pub most_failures: u32,
    /// Reading speed before it is measured, in counted characters per second.
    pub pace: f32,
    /// The slowest and the fastest speed of a person who reads.
    pub pace_range: (f32, f32),
    /// How much a new measure of the speed changes it, from 0 to 1.
    pub pace_change: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            weights: Weights::default(),
            doubt: 0.5,
            least_rank: 0.35,
            clash_rank: 0.0,
            near_best: 0.06,
            same_soundtrack: 0.05,
            local_file: 0.01,
            peak_in_time: 0.05,
            peak_distance: Duration::from_secs(20),
            most_skipped: 0.4,
            least_length: Duration::from_secs(60),
            least_play: Duration::from_secs(90),
            early: Duration::from_secs(15),
            longest_loop: Duration::from_mins(10),
            rest: Duration::from_mins(45),
            theme: 0.12,
            theme_rest: Duration::from_mins(15),
            theme_share: 0.3,
            most_themes: 5,
            theme_tracks: (3, 4),
            theme_spare: 6,
            theme_alike: 0.1,
            usual_length: Duration::from_mins(3),
            settle: Duration::from_secs(4),
            settle_after_jump: Duration::from_secs(30),
            idle: Duration::from_mins(10),
            start_limit: Duration::from_secs(20),
            most_failures: 3,
            pace: 18.0,
            pace_range: (4.0, 70.0),
            pace_change: 0.2,
        }
    }
}
