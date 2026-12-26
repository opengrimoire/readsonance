use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use readsonance_book::Locator;
use readsonance_director::{
    Change, Choices, Command, Config, Director, Event, NowPlaying, PlayId, Reason, Signal, Source,
    SourceKind, Status, ThemeChoice,
};
use readsonance_library::{BookChoices, BookId, BookTheme};
use readsonance_music::catalog::TrackId;
use readsonance_music::name_key;
use readsonance_music::vocabulary::Style;
use readsonance_scenes::{Character, CueSheet, character_at, joined};
use serde::{Deserialize, Serialize};

use crate::pool::{Pool, PoolTrack};
use crate::scenes::BookScenes;

/// Something that happened to the reading, the music or a player.
#[derive(Clone, Debug)]
pub enum Input {
    /// The person turned the music on or off.
    Music(bool),
    /// The person pressed pause.
    Pause,
    /// The person pressed play.
    Resume,
    /// The person wants another track.
    Skip,
    /// The person wants to hear this track now.
    Listen(TrackId),
    /// The person chose a volume, from 0 to 1.
    Volume(f32),
    /// The players that the person wants to use.
    Wanted(BTreeSet<SourceKind>),
    /// A book opened.
    Opened {
        /// The book.
        book: BookId,
        /// The lengths of its sections, in counted characters.
        sections: Vec<u32>,
        /// What the person chose for it before.
        choices: BookChoices,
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
    /// The characters of a book, the most important first.
    Characters {
        /// The book.
        book: BookId,
        /// The characters, without the joins of the person. Nothing, when they could not be found.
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
    /// Nobody knows whether the person still reads the open book, because their device does not
    /// answer. The track goes on to its end and nothing follows it, until [`Input::Shown`] or a
    /// button.
    Gone,
    /// What the person chose for a book now. The blocked tracks come from the pool.
    Choices {
        /// The book.
        book: BookId,
        /// All choices for it.
        choices: BookChoices,
    },
    /// The tracks that the person has now.
    Pool(Arc<Pool>),
    /// A player came or went.
    Available(SourceKind, bool),
    /// A player says something about a play.
    Heard(PlayId, Signal),
}

/// What one player must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Play this, and stop what the same player played before.
    Play(Start),
    /// Pause the track.
    Pause(PlayId),
    /// Continue the track.
    Resume(PlayId),
    /// Fade out and stop.
    Stop(PlayId),
    /// Use another volume, from 0 to 1.
    Volume(f32),
    /// The person wants music, so try again whether the player works.
    Check,
}

/// How to start a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    /// The number of this play.
    pub play: PlayId,
    /// What to play.
    pub source: Source,
    /// Where it starts.
    pub from: Duration,
    /// How it follows the track before it.
    pub change: Change,
    /// How loud a file feels, in LUFS, if that is known.
    pub volume: Option<f32>,
}

/// What the interface shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// What the director does.
    pub status: Status,
    /// The names of the track that plays or that the person paused.
    pub track: Option<TrackNames>,
    /// The character whose theme it is, when it plays for that reason.
    pub theme: Option<String>,
    /// The first place that names that character. A device that does not know the book sends it to
    /// the one that does, which knows the name.
    pub theme_place: Option<Locator>,
    /// The volume, from 0 to 1.
    pub volume: f32,
    /// The players that are there.
    pub available: BTreeSet<SourceKind>,
    /// The players that the person wants to use.
    pub wanted: BTreeSet<SourceKind>,
    /// The open book.
    pub book: Option<BookMusic>,
}

/// The music of the open book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookMusic {
    /// The book.
    pub id: BookId,
    /// The only style that plays.
    pub style: Option<Style>,
    /// Whether songs with words can play.
    pub lyrics: bool,
    /// The track that the person keeps for the book.
    pub lock: Option<Kept>,
    /// Another number after each change of the scenes, the choices, the tracks or the players.
    pub revision: u64,
    /// The scene that the person reads, if it is analyzed.
    pub scene: Option<SceneMusic>,
}

/// The music of a scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneMusic {
    /// Where the scene starts.
    pub start: Locator,
    /// Where it ends.
    pub end: Locator,
    /// The track that the person keeps for it.
    pub lock: Option<Kept>,
}

/// A track that the person keeps for a place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The track.
    pub track: TrackId,
    /// Its title, if this device knows the track.
    pub title: Option<String>,
    /// Whether this device has it.
    pub is_here: bool,
}

impl Kept {
    pub(crate) fn of(track: &TrackId, pool: &Pool) -> Self {
        let known = pool.track(track);
        Self {
            track: track.clone(),
            title: known.map(|track| track.title.clone()),
            is_here: known.is_some_and(|track| !track.track.sources.is_empty()),
        }
    }
}

/// The names of a track.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackNames {
    /// The title.
    pub title: String,
    /// Who made it.
    pub artist: Option<String>,
    /// The album, or the game, series or film.
    pub album: Option<String>,
}

impl From<&PoolTrack> for TrackNames {
    fn from(track: &PoolTrack) -> Self {
        Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
        }
    }
}

impl TrackNames {
    /// All words of the names, in the form that finds them in another writing.
    pub(crate) fn key(&self) -> String {
        let more = [&self.artist, &self.album].into_iter().flatten();
        let all: Vec<&str> = [&self.title]
            .into_iter()
            .chain(more)
            .map(String::as_str)
            .collect();
        name_key(&all.join(" "))
    }
}

/// A theme that the app suggested and the person heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeardTheme {
    /// The book.
    pub book: BookId,
    /// The first place that names the character.
    pub place: Locator,
    /// The tracks.
    pub tracks: Vec<TrackId>,
}

/// What became of the search for the characters of a book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CharacterSearch {
    /// It is not over.
    Running,
    /// All of them are known.
    Done,
    /// The text of the book could not be read.
    Failed,
}

/// Joins the reading, the director and the players. It has no clock and does no work of its own, so
/// a test can run hours of reading in a moment.
#[derive(Debug)]
pub struct Conductor {
    director: Director,
    pool: Arc<Pool>,
    book: Option<BookId>,
    choices: BookChoices,
    /// The characters of the book, without the joins of the person.
    characters: Vec<Character>,
    search: CharacterSearch,
    /// How many of the themes that the person heard in this book were given to store.
    stored_themes: usize,
    /// Grows with each change that another plan can come from.
    revision: u64,
    volume: f32,
    available: BTreeSet<SourceKind>,
    wanted: BTreeSet<SourceKind>,
    /// The last play that a player got.
    current: Option<(PlayId, SourceKind)>,
    /// A file that sounds until the browser starts.
    leaving: Option<PlayId>,
    names: Option<(TrackId, TrackNames)>,
}

impl Conductor {
    /// Starts with the music off and without tracks. `heard` says when each track was last heard.
    pub fn new(
        config: Config,
        seed: u64,
        heard: BTreeMap<TrackId, Duration>,
        volume: f32,
        wanted: BTreeSet<SourceKind>,
    ) -> Self {
        Self {
            director: Director::new(config, seed, heard),
            pool: Arc::default(),
            book: None,
            choices: BookChoices::default(),
            characters: Vec::new(),
            search: CharacterSearch::Running,
            stored_themes: 0,
            revision: 0,
            volume,
            available: BTreeSet::new(),
            wanted,
            current: None,
            leaving: None,
            names: None,
        }
    }

    /// Takes something that happened, and says what each player must do.
    pub fn handle(&mut self, now: Duration, input: Input) -> Vec<(SourceKind, Order)> {
        let is_new_plan = matches!(
            input,
            Input::Opened { .. }
                | Input::Closed
                | Input::Cues { .. }
                | Input::Characters { .. }
                | Input::Choices { .. }
                | Input::Pool(_)
                | Input::Available(..)
                | Input::Wanted(_)
        );
        let mut orders = Vec::new();
        let event = match input {
            Input::Music(on) => {
                if on {
                    orders.extend(self.check_players());
                }
                Event::Music(on)
            }
            Input::Pause => Event::Pause,
            Input::Resume => {
                orders.extend(self.check_players());
                Event::Resume
            }
            Input::Skip => Event::Skip,
            Input::Listen(track) => {
                orders.extend(self.check_players());
                Event::Listen(self.known(&track))
            }
            Input::Volume(volume) => {
                self.volume = if volume.is_finite() {
                    volume.clamp(0.0, 1.0)
                } else {
                    self.volume
                };
                return [SourceKind::Files, SourceKind::Youtube]
                    .map(|kind| (kind, Order::Volume(self.volume)))
                    .into();
            }
            Input::Wanted(wanted) => {
                self.wanted = wanted;
                let status = self.director.status();
                let refused = self
                    .current
                    .take_if(|(_, kind)| !self.wanted.contains(kind))
                    // A player that is gone already stopped.
                    .filter(|(_, kind)| self.available.contains(kind));
                orders.extend(refused.map(|(play, kind)| (kind, Order::Stop(play))));
                if refused.is_some() && matches!(status, Status::Playing(_) | Status::Planned(_)) {
                    // The person refused this source, not the music, so another one can go on.
                    let commands = self.director.handle(now, self.players());
                    orders.extend(self.route(commands));
                    Event::Resume
                } else {
                    self.players()
                }
            }
            Input::Available(kind, true) => {
                self.available.insert(kind);
                self.players()
            }
            Input::Available(kind, false) => {
                self.available.remove(&kind);
                self.players()
            }
            Input::Opened {
                book,
                sections,
                choices,
            } => {
                self.book = Some(book);
                self.choices = choices;
                self.characters.clear();
                self.search = CharacterSearch::Running;
                self.stored_themes = 0;
                // The book first, because the choices are about its places.
                let commands = self.director.handle(now, Event::Opened(sections));
                orders.extend(self.route(commands));
                Event::Choices(self.all_choices())
            }
            Input::Closed => {
                self.book = None;
                self.choices = BookChoices::default();
                self.characters.clear();
                self.search = CharacterSearch::Running;
                self.stored_themes = 0;
                Event::Closed
            }
            // A message about the book before this one can be late.
            Input::Cues { book, .. }
            | Input::Characters { book, .. }
            | Input::Shown { book, .. }
            | Input::Choices { book, .. }
                if self.book.as_ref() != Some(&book) =>
            {
                return orders;
            }
            Input::Cues {
                sheet, complete, ..
            } => Event::Cues { sheet, complete },
            Input::Shown { start, end, .. } => Event::Shown { start, end },
            Input::Gone => Event::Gone,
            Input::Characters { characters, .. } => {
                self.search = match characters {
                    Some(_) => CharacterSearch::Done,
                    None => CharacterSearch::Failed,
                };
                self.characters = characters.unwrap_or_default();
                self.cast()
            }
            Input::Choices { choices, .. } => {
                let has_new_joins = self.choices.joins != choices.joins;
                self.choices = choices;
                if has_new_joins {
                    // The characters first, because the themes are about them.
                    let cast = self.cast();
                    let commands = self.director.handle(now, cast);
                    orders.extend(self.route(commands));
                }
                Event::Choices(self.all_choices())
            }
            Input::Pool(pool) => {
                self.pool = pool;
                // The choices first, so that a blocked track never plays.
                let choices = Event::Choices(self.all_choices());
                let commands = self.director.handle(now, choices);
                orders.extend(self.route(commands));
                let tracks = self.pool.tracks().map(|track| track.track.clone());
                Event::Tracks(tracks.collect())
            }
            Input::Heard(play, signal) => {
                orders.extend(self.hear(play, signal));
                Event::Player(play, signal)
            }
        };
        self.revision += u64::from(is_new_plan);
        let commands = self.director.handle(now, event);
        orders.extend(self.route(commands));
        orders.extend(self.finish());
        orders
    }

    /// Does what the time asks for. Call it at [`Conductor::wake`].
    pub fn tick(&mut self, now: Duration) -> Vec<(SourceKind, Order)> {
        let commands = self.director.tick(now);
        let mut orders = self.route(commands);
        orders.extend(self.finish());
        orders
    }

    /// The next time that something can change by itself.
    pub fn wake(&self) -> Option<Duration> {
        self.director.wake()
    }

    /// When each track was last heard.
    pub fn heard(&self) -> &BTreeMap<TrackId, Duration> {
        self.director.heard()
    }

    /// What the interface shows.
    pub fn view(&self, now: Duration) -> View {
        View {
            status: self.director.status(),
            track: self.names.as_ref().map(|(_, names)| names.clone()),
            theme: self.theme_name(now),
            theme_place: self
                .theme_playing()
                .and_then(|track| self.director.theme_place(&track)),
            volume: self.volume,
            available: self.available.clone(),
            wanted: self.wanted.clone(),
            book: self.book.clone().map(|id| self.book_music(id, now)),
        }
    }

    /// The scenes of the open book and their music.
    pub fn scenes(&self, now: Duration) -> Option<(&BookId, BookScenes)> {
        let scenes = BookScenes::new(
            self.director.plan(now),
            Arc::clone(&self.pool),
            self.choices.joins.clone(),
            self.search,
        );
        Some((self.book.as_ref()?, scenes))
    }

    /// The themes of the open book that the person heard for the first time since the last call, so
    /// that they can be stored. Each one comes with the first place of its character.
    pub fn new_themes(&mut self) -> Vec<HeardTheme> {
        let kept = self.director.kept_themes();
        let characters = self.director.characters();
        let new = kept.iter().skip(self.stored_themes);
        let themes = new.filter_map(|(place, tracks)| {
            Some(HeardTheme {
                book: self.book.clone()?,
                place: characters[character_at(characters, *place)?].place,
                tracks: tracks.clone(),
            })
        });
        // Another device can have the music of a stored theme that is not here. That theme stays.
        let is_stored = |place: &Locator| {
            let character = character_at(characters, (place.section, place.offset));
            self.choices.kept_themes.iter().any(|(other, tracks)| {
                character_at(characters, (other.section, other.offset)) == character
                    && !tracks.iter().any(|track| self.pool.is_blocked(track))
            })
        };
        let themes = themes.filter(|theme| !is_stored(&theme.place));
        let themes: Vec<_> = themes.collect();
        self.stored_themes = kept.len();
        // From here, they follow the IDs of the pool as the ones that are stored already.
        for HeardTheme { place, tracks, .. } in &themes {
            let all = &mut self.choices.kept_themes;
            all.retain(|(other, _)| other != place);
            all.insert(0, (*place, tracks.clone()));
        }
        themes
    }

    /// The characters of the book, with the joins of the person.
    fn cast(&self) -> Event {
        let place = |place: &Locator| (place.section, place.offset);
        let joins = self.choices.joins.iter();
        let joins: Vec<_> = joins
            .map(|(one, other)| (place(one), place(other)))
            .collect();
        Event::Characters(joined(self.characters.clone(), &joins))
    }

    /// The track that plays, when it plays because it is the theme of somebody.
    fn theme_playing(&self) -> Option<TrackId> {
        let (Status::Playing(playing) | Status::Planned(playing) | Status::Paused(playing)) =
            self.director.status()
        else {
            return None;
        };
        let NowPlaying { track, reasons, .. } = playing;
        matches!(reasons.first(), Some(Reason::Theme(_))).then_some(track)
    }

    fn theme_name(&self, now: Duration) -> Option<String> {
        let name = self.director.theme_name(&self.theme_playing()?, now)?;
        Some(name.to_owned())
    }

    /// The name of the character that a place of the open book names, if the person has read a name
    /// of them.
    pub fn name_at(&self, place: &Locator, now: Duration) -> Option<&str> {
        self.director.name_at((place.section, place.offset), now)
    }

    /// The ID that a track has in the pool.
    fn known(&self, id: &TrackId) -> TrackId {
        let track = self.pool.track(id);
        track.map_or_else(|| id.clone(), |track| track.track.id.clone())
    }

    fn book_music(&self, id: BookId, now: Duration) -> BookMusic {
        let kept = |track: &TrackId| Kept::of(track, &self.pool);
        let choices = self.director.choices();
        BookMusic {
            id,
            style: choices.style,
            lyrics: choices.lyrics,
            revision: self.revision,
            lock: choices.book_lock.as_ref().map(kept),
            scene: self
                .director
                .scene_here(now)
                .map(|(scene, lock)| SceneMusic {
                    start: scene.start,
                    end: scene.end,
                    lock: lock.map(kept),
                }),
        }
    }

    fn players(&self) -> Event {
        Event::Players(self.available.intersection(&self.wanted).copied().collect())
    }

    /// Players that were gone can be back when the person asks for music.
    fn check_players(&self) -> Vec<(SourceKind, Order)> {
        self.wanted
            .difference(&self.available)
            .map(|kind| (*kind, Order::Check))
            .collect()
    }

    /// The choices of the person, with the ID that each track has in the pool.
    fn all_choices(&self) -> Choices {
        let known = |id: &TrackId| self.known(id);
        let place = |place: &Locator| (place.section, place.offset);
        let theme = |theme: &BookTheme| match theme {
            BookTheme::Automatic => ThemeChoice::Automatic,
            BookTheme::Off => ThemeChoice::Off,
            BookTheme::Tracks(tracks) => ThemeChoice::Tracks(tracks.iter().map(known).collect()),
        };
        Choices {
            blocked: self.pool.blocked().clone(),
            book_lock: self.choices.lock.as_ref().map(known),
            scene_locks: self
                .choices
                .scene_locks
                .iter()
                .map(|(place, id)| (*place, known(id)))
                .collect(),
            themes: self
                .choices
                .themes
                .iter()
                .map(|(character, choice)| (place(character), theme(choice)))
                .collect(),
            kept_themes: self
                .choices
                .kept_themes
                .iter()
                .map(|(character, tracks)| (place(character), tracks.iter().map(known).collect()))
                .collect(),
            scene_tags: self.choices.scene_tags.clone(),
            style: self.choices.style,
            lyrics: self.choices.lyrics,
        }
    }

    /// Gives each command to its player. Two files change with a cross-fade in the player of files.
    /// Between a file and a video, only one of them can sound.
    fn route(&mut self, commands: Vec<Command>) -> Vec<(SourceKind, Order)> {
        let mut orders = Vec::new();
        for command in commands {
            match command {
                Command::Play {
                    play,
                    track,
                    source,
                    from,
                    change,
                } => {
                    let kind = source.kind();
                    match (self.current.replace((play, kind)), kind) {
                        // An ad or a slow network comes first, and the file fills that time.
                        (Some((file, SourceKind::Files)), SourceKind::Youtube) => {
                            self.leaving = Some(file);
                        }
                        (Some((video, SourceKind::Youtube)), SourceKind::Files) => {
                            orders.push((SourceKind::Youtube, Order::Stop(video)));
                            // The player of files changes from this one to the new one.
                            self.leaving = None;
                        }
                        _ => {}
                    }
                    let volume = match &source {
                        Source::File(file) => self.pool.volume(*file),
                        Source::Youtube(_) => None,
                    };
                    self.names = self.names_of(track);
                    let start = Start {
                        play,
                        source,
                        from,
                        change,
                        volume,
                    };
                    orders.push((kind, Order::Play(start)));
                }
                Command::Pause(play) => {
                    orders.extend(self.stop_leaving());
                    orders.extend(self.to_player(play, Order::Pause(play)));
                }
                Command::Resume(play) => {
                    orders.extend(self.to_player(play, Order::Resume(play)));
                }
                Command::Stop(play) => {
                    orders.extend(self.stop_leaving());
                    orders.extend(self.to_player(play, Order::Stop(play)));
                    self.current = None;
                }
            }
        }
        orders
    }

    fn names_of(&self, id: TrackId) -> Option<(TrackId, TrackNames)> {
        let names = self.pool.track(&id)?.into();
        Some((id, names))
    }

    fn to_player(&self, play: PlayId, order: Order) -> Option<(SourceKind, Order)> {
        let (current, kind) = self.current?;
        (current == play).then_some((kind, order))
    }

    /// The file gives way when the browser makes a sound. The sound of an ad counts too.
    fn hear(&mut self, play: PlayId, signal: Signal) -> Option<(SourceKind, Order)> {
        let is_there = matches!(signal, Signal::Sounding | Signal::Holding | Signal::Blocked);
        if is_there && self.current == Some((play, SourceKind::Youtube)) {
            self.stop_leaving()
        } else {
            None
        }
    }

    fn stop_leaving(&mut self) -> Option<(SourceKind, Order)> {
        let file = self.leaving.take()?;
        Some((SourceKind::Files, Order::Stop(file)))
    }

    /// After the last command: when the director plays nothing, no file waits for the browser.
    fn finish(&mut self) -> Option<(SourceKind, Order)> {
        match self.director.status() {
            Status::Playing(_) | Status::Planned(_) | Status::Paused(_) => None,
            Status::Off | Status::Waiting { .. } | Status::Unavailable { .. } => {
                self.names = None;
                self.current = None;
                self.stop_leaving()
            }
        }
    }
}
