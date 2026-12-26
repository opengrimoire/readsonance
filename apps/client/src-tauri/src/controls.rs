//! The controls of the music that a phone shows outside of the app: on the lock screen, in the
//! notifications and on headphones.
//!
//! This module only decides. It says what the system shows, and which button of the player each
//! event of the system presses.

use readsonance_director::{Silence, Status};
use readsonance_sync::{Place, Press, StageView};
use serde::{Deserialize, Serialize};

/// What the system shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// The title of the track. There is none in a silence.
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    state: Now,
    sound: Focus,
}

/// Whether the music plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Now {
    Playing,
    /// It is on, and no track fits now.
    Silent,
    Paused,
}

/// Which app makes sound. Android lets only one app have it, and the others must stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Focus {
    /// This app needs it now.
    Take,
    /// It stays as it is.
    Keep,
    /// Another app can have it.
    Leave,
}

/// What the person did outside of the app, or what the system did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    /// The person pressed play.
    Play,
    /// The person pressed pause.
    Pause,
    /// The person asked for another track.
    Next,
    /// Another app makes sound now, such as another player.
    SoundLost,
    /// Another app makes sound for a moment, such as a call.
    SoundAway,
    /// The other app ended.
    SoundBack,
    /// The headphones are gone.
    Unplugged,
}

/// Whether the music waits for another app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hold {
    #[default]
    None,
    /// The player got the pause, and did not answer yet.
    Asked,
    /// The player is paused.
    Paused,
}

/// Joins the player with the controls of the system.
#[derive(Debug, Default)]
pub struct Controls {
    hold: Hold,
}

impl Controls {
    /// What the system shows for a state of the music, or nothing when this device plays none.
    pub fn show(&mut self, view: &StageView) -> Option<Shown> {
        let state = playing(view);
        self.hold = match (self.hold, state) {
            (Hold::Asked | Hold::Paused, Some(Now::Paused)) => Hold::Paused,
            (Hold::Asked, Some(Now::Playing)) => Hold::Asked,
            _ => Hold::None,
        };
        let state = state?;
        let sound = match state {
            _ if self.hold != Hold::None => Focus::Keep,
            Now::Playing => Focus::Take,
            Now::Silent => Focus::Keep,
            Now::Paused => Focus::Leave,
        };
        let track = view.player.track.as_ref();
        Some(Shown {
            title: track.map(|track| track.title.clone()),
            artist: track.and_then(|track| track.artist.clone()),
            album: track.and_then(|track| track.album.clone()),
            state,
            sound,
        })
    }

    /// The button that an event presses.
    pub fn hear(&mut self, event: Event, view: &StageView) -> Option<Press> {
        let state = playing(view)?;
        let hold = std::mem::take(&mut self.hold);
        match (event, state) {
            (Event::Play, Now::Paused) => Some(Press::Resume),
            (Event::SoundBack, Now::Paused) if hold != Hold::None => Some(Press::Resume),
            // The sound came back before the player answered.
            (Event::SoundBack, Now::Playing) if hold == Hold::Asked => Some(Press::Resume),
            (Event::Next, Now::Playing | Now::Paused) => Some(Press::Skip),
            (Event::SoundAway, Now::Playing) => {
                self.hold = Hold::Asked;
                Some(Press::Pause)
            }
            (Event::SoundAway, Now::Paused) => {
                self.hold = hold;
                None
            }
            (Event::Pause | Event::SoundLost | Event::Unplugged, Now::Playing) => {
                Some(Press::Pause)
            }
            // There is no track to pause, and the next one must not start by itself.
            (Event::Pause | Event::SoundLost | Event::Unplugged, Now::Silent) => {
                Some(Press::Music(false))
            }
            _ => None,
        }
    }
}

/// Whether music plays on this device, or nothing when it is off.
const fn playing(view: &StageView) -> Option<Now> {
    if matches!(view.place, Place::There { .. }) {
        return None;
    }
    match view.player.status {
        Status::Playing(_) | Status::Planned(_) => Some(Now::Playing),
        Status::Paused(_) => Some(Now::Paused),
        // The person reads on the other device and can go on at any moment. The service must live until
        // then, because Android does not start a new one while this phone is in a pocket.
        Status::Waiting {
            silence: Silence::Idle,
        } if matches!(view.place, Place::Serving { .. }) => Some(Now::Silent),
        Status::Waiting {
            silence: Silence::Idle,
        }
        | Status::Off
        | Status::Unavailable { .. } => None,
        Status::Waiting { .. } => Some(Now::Silent),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use serde_json::{Value, json};

    use super::*;

    /// The music of this device, with a status as the player sends it.
    fn music(status: &Value) -> StageView {
        StageView {
            player: serde_json::from_value(json!({
                "status": status,
                "track": { "title": "Harbor", "artist": "Someone", "album": null },
                "theme": null,
                "theme_place": null,
                "volume": 0.7,
                "available": ["files"],
                "wanted": ["files"],
                "book": null,
            }))
            .unwrap(),
            place: Place::Here { notice: None },
        }
    }

    fn with_track(state: &str) -> StageView {
        music(&json!({
            "state": state,
            "play": 1,
            "track": "000000000001",
            "source": { "file": 1 },
            "reasons": [],
            "sound": "sounding",
        }))
    }

    fn silent(why: &str) -> StageView {
        music(&json!({ "state": "waiting", "silence": why }))
    }

    /// What the system shows, in short.
    fn shown(controls: &mut Controls, view: &StageView) -> Option<(Now, Focus)> {
        let shown = controls.show(view)?;
        Some((shown.state, shown.sound))
    }

    #[test]
    fn a_call_stops_the_music_and_its_end_brings_it_back() {
        let mut controls = Controls::default();
        let (playing, paused) = (with_track("playing"), with_track("paused"));
        let take = Some((Now::Playing, Focus::Take));
        assert_eq!(shown(&mut controls, &playing), take);

        assert_eq!(
            controls.hear(Event::SoundAway, &playing),
            Some(Press::Pause)
        );
        // The player did not answer yet, and the call must keep the sound.
        let keep = Some((Now::Playing, Focus::Keep));
        assert_eq!(shown(&mut controls, &playing), keep);
        let held = Some((Now::Paused, Focus::Keep));
        assert_eq!(shown(&mut controls, &paused), held);

        assert_eq!(
            controls.hear(Event::SoundBack, &paused),
            Some(Press::Resume)
        );
        assert_eq!(shown(&mut controls, &playing), take);
    }

    #[test]
    fn a_pause_of_the_person_stays_after_a_call() {
        let mut controls = Controls::default();
        let paused = with_track("paused");
        let left = Some((Now::Paused, Focus::Leave));
        assert_eq!(shown(&mut controls, &paused), left);
        assert_eq!(controls.hear(Event::SoundAway, &paused), None);
        assert_eq!(controls.hear(Event::SoundBack, &paused), None);

        // The person pauses during the call.
        let playing = with_track("playing");
        controls.hear(Event::SoundAway, &playing);
        shown(&mut controls, &paused);
        assert_eq!(controls.hear(Event::Pause, &paused), None);
        assert_eq!(controls.hear(Event::SoundBack, &paused), None);
    }

    #[test]
    fn a_call_that_ends_at_once_does_not_leave_the_music_paused() {
        let mut controls = Controls::default();
        let playing = with_track("playing");
        controls.hear(Event::SoundAway, &playing);
        assert_eq!(
            controls.hear(Event::SoundBack, &playing),
            Some(Press::Resume)
        );
    }

    #[test]
    fn another_player_or_lost_headphones_pause_the_track_for_good() {
        for event in [Event::SoundLost, Event::Unplugged] {
            let mut controls = Controls::default();
            assert_eq!(
                controls.hear(event, &with_track("planned")),
                Some(Press::Pause)
            );
            assert_eq!(controls.hear(event, &with_track("paused")), None);
            assert_eq!(controls.hear(Event::SoundBack, &with_track("paused")), None);
        }
    }

    #[test]
    fn no_track_starts_later_when_the_person_stops_a_silence() {
        for event in [Event::Pause, Event::SoundLost, Event::Unplugged] {
            let mut controls = Controls::default();
            assert_eq!(
                controls.hear(event, &silent("no-fit")),
                Some(Press::Music(false))
            );
        }
        // A call in a silence changes nothing. A track that starts before its end gets the event again.
        let mut controls = Controls::default();
        assert_eq!(controls.hear(Event::SoundAway, &silent("no-fit")), None);
    }

    #[test]
    fn the_buttons_of_the_system_are_the_ones_of_the_player() {
        let mut controls = Controls::default();
        let (playing, paused) = (with_track("playing"), with_track("paused"));
        assert_eq!(controls.hear(Event::Play, &paused), Some(Press::Resume));
        assert_eq!(controls.hear(Event::Play, &playing), None);
        assert_eq!(controls.hear(Event::Pause, &playing), Some(Press::Pause));
        assert_eq!(controls.hear(Event::Next, &playing), Some(Press::Skip));
        assert_eq!(controls.hear(Event::Next, &silent("no-fit")), None);
    }

    #[test]
    fn the_system_shows_only_the_music_of_this_phone() {
        let mut controls = Controls::default();
        assert_eq!(controls.show(&music(&json!({ "state": "off" }))), None);
        assert_eq!(controls.show(&silent("idle")), None);
        let quiet = Some((Now::Silent, Focus::Keep));
        assert_eq!(shown(&mut controls, &silent("no-fit")), quiet);

        let there = StageView {
            place: Place::There {
                device: "0123456789abcdef0123456789abcdef"
                    .to_owned()
                    .try_into()
                    .unwrap(),
                is_connected: true,
            },
            ..with_track("playing")
        };
        assert_eq!(controls.show(&there), None);
        assert_eq!(controls.hear(Event::Unplugged, &there), None);
    }

    #[test]
    fn a_phone_that_plays_for_another_device_stays_ready_when_the_person_rests() {
        let serving = StageView {
            place: Place::Serving {
                device: "0123456789abcdef0123456789abcdef"
                    .to_owned()
                    .try_into()
                    .unwrap(),
                is_connected: true,
            },
            ..silent("idle")
        };
        let quiet = Some((Now::Silent, Focus::Keep));
        assert_eq!(shown(&mut Controls::default(), &serving), quiet);
    }
}
