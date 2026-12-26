//! What the device that reads and the device that plays say to each other. Nothing here has text of
//! a book: the names of the characters stay where the book is.

use std::collections::BTreeSet;

use readsonance_book::Locator;
use readsonance_director::SourceKind;
use readsonance_library::BookId;
use readsonance_playback::{Input, View};
use readsonance_scenes::{Character, CueSheet, Mention, Role};
use serde::{Deserialize, Serialize};

/// The most sections of a book. Real ones have some hundreds.
const MOST_SECTIONS: usize = 100_000;
/// The most characters of a book. The analysis finds fewer.
const MOST_CHARACTERS: usize = 200;
/// The most places that name the characters of a book. With this many, the message is still smaller
/// than the largest one of a device.
const MOST_MENTIONS: usize = 100_000;

/// The number of one reading session. The device that reads makes it.
pub(crate) type Token = u64;

/// How a device wants to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Manner {
    /// The connection of a session broke, and the device calls again by itself.
    Again,
    /// The person asked for it.
    Asked,
    /// The person knows that the other device is busy, and wants it anyway.
    Replace,
}

/// Why the device that plays ended the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum End {
    /// It plays for another device, or for its own person.
    Taken,
    /// It does not trust the other device any more.
    Unpaired,
    /// It did not understand a message.
    Failed,
}

/// A button of the player.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Press {
    /// Turns the music on or off.
    Music(bool),
    /// Pauses the track.
    Pause,
    /// Continues.
    Resume,
    /// Asks for another track.
    Skip,
    /// Changes the volume, from 0 to 1.
    Volume(f32),
    /// Chooses the players.
    Sources(BTreeSet<SourceKind>),
    /// Opens the tab of YouTube.
    Youtube,
}

impl Press {
    /// What the player gets. The tab of the browser is not its work.
    pub(crate) fn input(self) -> Option<Input> {
        Some(match self {
            Self::Music(on) => Input::Music(on),
            Self::Pause => Input::Pause,
            Self::Resume => Input::Resume,
            Self::Skip => Input::Skip,
            Self::Volume(volume) => Input::Volume(volume),
            Self::Sources(sources) => Input::Wanted(sources),
            Self::Youtube => return None,
        })
    }
}

/// A character without the names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Person {
    place: Locator,
    mentions: Vec<(u32, u32, Role)>,
}

impl Person {
    /// The characters as they can travel. Nothing, when there are too many places, which no real
    /// book has. Then the music has no themes.
    pub fn all(characters: &[Character]) -> Option<Vec<Self>> {
        let mentions = characters.iter().map(|one| one.mentions.len());
        if characters.len() > MOST_CHARACTERS || mentions.sum::<usize>() > MOST_MENTIONS {
            return None;
        }
        let person = |character: &Character| Self {
            place: character.place,
            mentions: character
                .mentions
                .iter()
                .map(|one| (one.section, one.offset, one.role))
                .collect(),
        };
        Some(characters.iter().map(person).collect())
    }

    pub fn character(self) -> Character {
        let mentions = self.mentions.into_iter();
        Character {
            spellings: Vec::new(),
            mentions: mentions
                .map(|(section, offset, role)| Mention {
                    section,
                    offset,
                    role,
                })
                .collect(),
            place: self.place,
            is_joined: false,
        }
    }

    /// Whether the places are in order and inside of the book.
    fn is_sound(&self, sections: &[u32]) -> bool {
        let place = |mention: &(u32, u32, Role)| (mention.0, mention.1);
        self.mentions
            .iter()
            .any(|mention| place(mention) == (self.place.section, self.place.offset))
            && self.mentions.is_sorted_by_key(place)
            && self
                .mentions
                .iter()
                .all(|(section, offset, _)| is_inside(*section, *offset, sections))
    }
}

fn is_inside(section: u32, offset: u32, sections: &[u32]) -> bool {
    let section = usize::try_from(section)
        .ok()
        .and_then(|section| sections.get(section));
    section.is_some_and(|length| offset <= *length)
}

/// A message between the device that reads and the one that plays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Message {
    /// The first message of the device that reads.
    Start { token: Token, manner: Manner },
    /// Its book.
    Opened { book: BookId, sections: Vec<u32> },
    /// No book is open.
    Closed,
    /// The scenes of the book.
    Cues { sheet: CueSheet, complete: bool },
    /// Where the book names its characters.
    Characters(Vec<Person>),
    /// What is on the screen.
    Shown { start: Locator, end: Locator },
    /// The person pressed a button.
    Pressed(Press),
    /// The person does not want the music there any more.
    Leave,

    /// The device plays for this session now. It has this book, if the session is not new.
    Welcome { is_new: bool, book: Option<BookId> },
    /// The device plays for somebody else.
    Busy,
    /// The device does not know the session any more.
    Unknown,
    /// What it plays.
    Plays(Box<View>),
    /// The session is over.
    Over(End),

    /// The device is there.
    Alive,
}

impl Message {
    /// Whether a new message of the same kind makes an older one useless.
    fn replaces(&self, older: &Self) -> bool {
        use std::mem::discriminant;
        match self {
            Self::Opened { .. } | Self::Closed => matches!(
                older,
                Self::Opened { .. }
                    | Self::Closed
                    | Self::Cues { .. }
                    | Self::Characters(_)
                    | Self::Shown { .. }
            ),
            Self::Cues { .. }
            | Self::Characters(_)
            | Self::Shown { .. }
            | Self::Plays(_)
            | Self::Alive => discriminant(self) == discriminant(older),
            _ => false,
        }
    }

    /// Adds the message to the ones that wait, and takes the useless ones out.
    pub fn join(self, waiting: &mut Vec<Self>) {
        waiting.retain(|older| !self.replaces(older));
        waiting.push(self);
    }

    /// Whether a message of the device that reads makes sense for its book.
    pub fn is_sound(&self, sections: &[u32]) -> bool {
        match self {
            Self::Opened { sections, .. } => sections.len() <= MOST_SECTIONS,
            Self::Cues { sheet, .. } => sheet.is_sound(sections),
            Self::Characters(people) => {
                let mentions = people.iter().map(|person| person.mentions.len());
                people.len() <= MOST_CHARACTERS
                    && mentions.sum::<usize>() <= MOST_MENTIONS
                    && people.iter().all(|person| person.is_sound(sections))
            }
            Self::Shown { start, end } => {
                is_inside(start.section, start.offset, sections)
                    && is_inside(end.section, end.offset, sections)
            }
            Self::Pressed(Press::Volume(volume)) => (0.0..=1.0).contains(volume),
            Self::Closed | Self::Pressed(_) | Self::Leave | Self::Alive => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

    use readsonance_scenes::Spelling;

    use super::*;

    fn at(offset: u32) -> Locator {
        Locator {
            section: 0,
            offset,
            context: 0,
        }
    }

    fn shown(offset: u32) -> Message {
        Message::Shown {
            start: at(offset),
            end: at(offset),
        }
    }

    fn mention(offset: u32) -> Mention {
        Mention {
            section: 0,
            offset,
            role: Role::Speaks,
        }
    }

    fn character(offsets: &[u32]) -> Character {
        Character {
            spellings: vec![Spelling {
                text: "Heathcliff".to_owned(),
                count: 3,
                first: mention(5),
            }],
            mentions: offsets.iter().copied().map(mention).collect(),
            place: at(offsets[0]),
            is_joined: true,
        }
    }

    #[test]
    fn a_name_never_travels() {
        let people = Person::all(&[character(&[5, 9])]).unwrap();
        let text = serde_json::to_string(&Message::Characters(people.clone())).unwrap();
        assert!(!text.contains("Heathcliff"), "{text}");
        let there = people.into_iter().next().unwrap().character();
        assert!(there.spellings.is_empty());
        assert_eq!(there.mentions, character(&[5, 9]).mentions);
    }

    #[test]
    fn only_the_newest_of_what_waits_travels() {
        let mut waiting = Vec::new();
        let skip = Message::Pressed(Press::Skip);
        for message in [shown(1), skip.clone(), shown(2), skip.clone(), shown(3)] {
            message.join(&mut waiting);
        }
        assert_eq!(waiting, [skip.clone(), skip.clone(), shown(3)]);
        Message::Closed.join(&mut waiting);
        assert_eq!(waiting, [skip.clone(), skip, Message::Closed]);
    }

    #[test]
    fn a_place_outside_of_the_book_is_not_sound() {
        let sections = [10];
        assert!(shown(10).is_sound(&sections));
        assert!(!shown(11).is_sound(&sections));
        assert!(!shown(0).is_sound(&[]));
        let people = |offsets: &[u32]| {
            let people = Person::all(&[character(offsets)]).unwrap();
            Message::Characters(people).is_sound(&sections)
        };
        assert!(people(&[5, 9]));
        assert!(!people(&[5, 11]));
        assert!(!people(&[9, 5]));
        assert!(!Message::Pressed(Press::Volume(f32::NAN)).is_sound(&sections));
        assert!(!Message::Busy.is_sound(&sections));
    }

    #[test]
    fn the_largest_message_fits_on_the_way() {
        let longest = u32::MAX / 2;
        let offsets = vec![longest; MOST_MENTIONS];
        let people = Person::all(&[character(&offsets)]).unwrap();
        let size = serde_json::to_vec(&Message::Characters(people)).unwrap();
        assert!(size.len() < crate::wire::LARGE, "{}", size.len());
        assert!(Person::all(&[character(&offsets), character(&[1])]).is_none());
    }
}
