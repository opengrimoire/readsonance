//! The way between the conductor and the tab of a YouTube session.

use readsonance_browser as browser;
use readsonance_director::{PlayId, Signal, Source, SourceKind};

use crate::{Input, Order};

/// What the tab must do for an order. The result is `None` when there is nothing to do.
///
/// Only a button of the person opens a tab, so [`Order::Check`] does nothing.
pub fn order_for_tab(order: Order) -> Option<browser::Order> {
    Some(match order {
        Order::Play(start) => {
            let Source::Youtube(video) = start.source else {
                return None;
            };
            browser::Order::Play {
                play: start.play.0,
                video: browser::Video::new(video.as_str())?,
                from: start.from.as_secs_f64(),
            }
        }
        Order::Pause(play) => browser::Order::Pause { play: play.0 },
        Order::Resume(play) => browser::Order::Resume { play: play.0 },
        Order::Stop(play) => browser::Order::Stop { play: play.0 },
        Order::Volume(volume) => browser::Order::Volume { volume },
        Order::Check => return None,
    })
}

/// What a report of the tab means.
#[derive(Clone, Debug)]
pub enum FromTab {
    /// Something for the conductor.
    Input(Input),
    /// The video of this play is not available for this person.
    Unavailable(PlayId),
}

impl From<browser::Report> for FromTab {
    fn from(report: browser::Report) -> Self {
        let (play, signal) = match report {
            browser::Report::Connected => {
                return Self::Input(Input::Available(SourceKind::Youtube, true));
            }
            browser::Report::Over => {
                return Self::Input(Input::Available(SourceKind::Youtube, false));
            }
            browser::Report::Signal { play, signal } => (PlayId(play), signal),
        };
        let signal = match signal {
            browser::Signal::Unavailable => return Self::Unavailable(play),
            browser::Signal::Sounding => Signal::Sounding,
            browser::Signal::Holding => Signal::Holding,
            browser::Signal::Blocked => Signal::Blocked,
            browser::Signal::Ended => Signal::Ended,
            browser::Signal::Failed => Signal::Failed,
            browser::Signal::Paused => Signal::Paused,
            browser::Signal::Resumed => Signal::Resumed,
            browser::Signal::Taken => Signal::Taken,
        };
        Self::Input(Input::Heard(play, signal))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use readsonance_director::{Change, FileId};

    use super::*;
    use crate::Start;

    fn start(source: Source) -> Order {
        Order::Play(Start {
            play: PlayId(7),
            source,
            from: Duration::from_millis(1500),
            change: Change::Person,
            volume: None,
        })
    }

    #[test]
    fn a_play_goes_to_the_tab_only_when_it_is_a_video() {
        let video = "AAAAAAAAAAA".to_owned().try_into();
        let order = video.map(|video| order_for_tab(start(Source::Youtube(video))));
        let expected = browser::Video::new("AAAAAAAAAAA").map(|video| browser::Order::Play {
            play: 7,
            video,
            from: 1.5,
        });
        assert!(expected.is_some());
        assert_eq!(order.ok(), Some(expected));
        assert_eq!(order_for_tab(start(Source::File(FileId(1)))), None);
    }

    #[test]
    fn a_check_of_the_player_never_opens_the_browser() {
        assert_eq!(order_for_tab(Order::Check), None);
    }

    #[test]
    fn a_video_that_is_gone_is_different_from_one_that_failed() {
        let from = |signal| FromTab::from(browser::Report::Signal { play: 7, signal });
        let gone = from(browser::Signal::Unavailable);
        assert!(matches!(gone, FromTab::Unavailable(PlayId(7))));
        let failed = from(browser::Signal::Failed);
        assert!(matches!(
            failed,
            FromTab::Input(Input::Heard(PlayId(7), Signal::Failed))
        ));
    }
}
