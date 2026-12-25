//! The book that is open on this device, with all that a player needs to follow it.

use readsonance_book::Locator;
use readsonance_library::BookId;
use readsonance_playback::Input;
use readsonance_scenes::{Character, CueSheet};

use super::message::{Message, Person};

/// Something that happened to the reading on this device.
#[derive(Clone, Debug)]
pub enum Read {
    /// A book opened.
    Opened {
        /// The book.
        book: BookId,
        /// The lengths of its sections, in counted characters.
        sections: Vec<u32>,
    },
    /// The book closed.
    Closed,
    /// The scenes of a book that are known now.
    Cues {
        /// The book.
        book: BookId,
        /// The scenes.
        sheet: CueSheet,
        /// Whether the whole book is analyzed.
        complete: bool,
    },
    /// The characters of a book.
    Characters {
        /// The book.
        book: BookId,
        /// The characters. Nothing, when they could not be found.
        characters: Option<Vec<Character>>,
    },
    /// The part of a book on the screen.
    Shown {
        /// The book.
        book: BookId,
        /// The first character.
        start: Locator,
        /// The place after the last character.
        end: Locator,
    },
}

impl Read {
    /// What a player gets. The opening needs the choices of the person too, so it is not here.
    pub(super) fn input(self) -> Option<Input> {
        Some(match self {
            Self::Opened { .. } => return None,
            Self::Closed => Input::Closed,
            Self::Cues {
                book,
                sheet,
                complete,
            } => Input::Cues {
                book,
                sheet,
                complete,
            },
            Self::Characters { book, characters } => Input::Characters { book, characters },
            Self::Shown { book, start, end } => Input::Shown { book, start, end },
        })
    }

    /// What another device gets. Nothing, when it does not help that device.
    pub(super) fn message(&self, sections: &[u32]) -> Option<Message> {
        match self {
            Self::Opened { book, sections } => Some(Message::Opened {
                book: book.clone(),
                sections: sections.clone(),
            }),
            Self::Closed => Some(Message::Closed),
            Self::Cues {
                sheet, complete, ..
            } => Some(Message::Cues {
                sheet: sheet.clone(),
                complete: *complete,
            }),
            Self::Characters { characters, .. } => {
                let people = Person::all(characters.as_deref()?)?;
                Some(Message::Characters(people))
            }
            Self::Shown { start, end, .. } => Some(Message::Shown {
                start: inside(*start, sections)?,
                end: inside(*end, sections)?,
            }),
        }
    }
}

/// The nearest place that the section has. The other device refuses any other.
fn inside(place: Locator, sections: &[u32]) -> Option<Locator> {
    let length = sections.get(usize::try_from(place.section).ok()?)?;
    Some(Locator {
        offset: place.offset.min(*length),
        ..place
    })
}

/// The last of each thing that happened to the open book. It is enough to start again anywhere.
#[derive(Clone, Debug)]
pub(super) struct Reading {
    pub book: BookId,
    pub sections: Vec<u32>,
    cues: Option<Read>,
    characters: Option<Read>,
    shown: Option<Read>,
}

impl Reading {
    /// Remembers what happened. Says whether it is about the open book: a message about the book
    /// before can be late.
    pub fn follow(open: &mut Option<Self>, read: &Read) -> bool {
        let place = match (read, open.as_mut()) {
            (Read::Opened { book, sections }, _) => {
                *open = Some(Self {
                    book: book.clone(),
                    sections: sections.clone(),
                    cues: None,
                    characters: None,
                    shown: None,
                });
                return true;
            }
            (Read::Closed, _) => return open.take().is_some(),
            (_, None) => return false,
            (Read::Cues { book, .. }, Some(open)) if *book == open.book => &mut open.cues,
            (Read::Characters { book, .. }, Some(open)) if *book == open.book => {
                &mut open.characters
            }
            (Read::Shown { book, .. }, Some(open)) if *book == open.book => &mut open.shown,
            _ => return false,
        };
        *place = Some(read.clone());
        true
    }

    /// All that happened after the opening, in an order that a player can follow.
    pub fn rest(&self) -> impl Iterator<Item = &Read> {
        [&self.characters, &self.cues, &self.shown]
            .into_iter()
            .flatten()
    }
}
