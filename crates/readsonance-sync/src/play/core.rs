//! Decides where the music plays. It has no clock and no connection of its own, so a test can lose
//! a connection for a minute in no time.

use std::collections::BTreeMap;

use readsonance_book::Locator;
use readsonance_director::Status;
use readsonance_library::{BookId, DeviceId, Merged};
use readsonance_music::catalog::TrackId;
use readsonance_playback::{Input, View};
use tokio::time::Instant;

use super::message::{End, Manner, Message, Press, Token};
use super::reading::{Read, Reading};
use super::{Notice, Place, Times, Why};
use crate::service::Trouble;

/// The connections of other devices that did not say yet what they want.
const MOST_WAITING: usize = 4;

/// The number of a connection. A new one never gets the number of an old one.
pub(super) type LineId = u64;

/// Something that the core wants. The order matters.
#[derive(Clone, Debug)]
pub(super) enum Effect {
    /// Tell the music of this device.
    Session(Input),
    /// Open a book there, with the choices of the person.
    Open { book: BookId, sections: Vec<u32> },
    /// Read the choices of the person for the book again.
    Choices(BookId),
    /// Read the tracks of the person again.
    Tracks,
    /// Open the tab of YouTube.
    Youtube,
    /// Call a device. A first call brings the changes of the person before.
    Call {
        line: LineId,
        device: DeviceId,
        is_first: bool,
    },
    /// Give the changes of the person to a device now.
    Exchange(DeviceId),
    /// Say this on a connection.
    Send(LineId, Message),
    /// End a connection after what was said.
    Hang(LineId),
}

/// A connection that works.
#[derive(Clone, Copy, Debug)]
struct Line {
    id: LineId,
    /// When this device must say again that it is there.
    beat: Instant,
}

/// How the device that reads is joined with the one that plays.
#[derive(Clone, Copy, Debug)]
enum Link {
    Up(Line),
    /// A call that the other device did not accept yet.
    Calling(LineId),
    /// It calls again at this time.
    Resting(Instant),
}

impl Link {
    fn is_calling(&self, line: LineId) -> bool {
        matches!(self, Self::Calling(own) if *own == line)
    }

    fn is_up(&self, line: LineId) -> bool {
        matches!(self, Self::Up(own) if own.id == line)
    }
}

/// How the last try to use another device ended.
#[derive(Debug)]
struct Ended {
    notice: Notice,
    /// Whether the music played there, or on the device before, so another try turns it on again.
    is_on: bool,
}

/// A device that still plays for this one, because the person ended it without a connection.
#[derive(Debug)]
struct Farewell {
    device: DeviceId,
    token: Token,
    /// The call that brings the last word. It is never up.
    link: Link,
    /// After this moment, that device ends its music alone.
    until: Instant,
}

/// Where the music plays. There is only one state for both roles, so a device can never play for
/// another one while its own music plays elsewhere.
#[derive(Debug)]
enum State {
    /// The music of this device plays for its own book.
    Here(Option<Ended>),
    /// The person wants to use another device, which did not accept yet. Until then, nothing
    /// changes here.
    Joining {
        device: DeviceId,
        token: Token,
        manner: Manner,
        line: LineId,
        /// When this device stops waiting. There is no limit until the call is there.
        until: Option<Instant>,
        /// Whether the music played on another device before.
        is_on: bool,
    },
    /// The music of the own book plays on another device.
    There {
        device: DeviceId,
        token: Token,
        /// When that device said something.
        heard: Instant,
        link: Link,
        view: Option<Box<View>>,
    },
    /// This device plays for the book of another one.
    Serving {
        device: DeviceId,
        token: Token,
        heard: Instant,
        line: Option<Line>,
        open: Option<(BookId, Vec<u32>)>,
        /// The connection was away for too long, so nothing follows this track.
        is_gone: bool,
    },
}

#[derive(Debug)]
pub(super) struct Core {
    times: Times,
    /// The book that is open on this device.
    own: Option<Reading>,
    state: State,
    farewell: Option<Farewell>,
    /// Connections that did not say yet what they want.
    waiting: BTreeMap<LineId, (DeviceId, Instant)>,
    last_line: LineId,
    /// What the music of this device does.
    local: View,
    effects: Vec<Effect>,
}

fn is_on(view: &View) -> bool {
    view.status != Status::Off
}

impl Core {
    pub fn new(times: Times, local: View) -> Self {
        Self {
            times,
            own: None,
            state: State::Here(None),
            farewell: None,
            waiting: BTreeMap::new(),
            last_line: 0,
            local,
            effects: Vec::new(),
        }
    }

    /// What must happen now. Each effect comes only once.
    pub fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Something happened to the reading on this device.
    pub fn read(&mut self, read: Read) {
        if !Reading::follow(&mut self.own, &read) {
            return;
        }
        match &self.state {
            // The music belongs to another device. The book waits.
            State::Serving { .. } => return,
            State::There {
                link: Link::Up(line),
                ..
            } => {
                let sections = self.own.as_ref().map_or(&[][..], |own| &own.sections);
                if let Some(message) = read.message(sections) {
                    self.effects.push(Effect::Send(line.id, message));
                }
            }
            _ => {}
        }
        self.tell_session(read);
    }

    fn tell_session(&mut self, read: Read) {
        self.effects.push(match read {
            Read::Opened { book, sections } => Effect::Open { book, sections },
            read => match read.input() {
                Some(input) => Effect::Session(input),
                None => return,
            },
        });
    }

    /// The person changed a choice for a book on this device.
    pub fn choose(&mut self, book: &BookId) {
        self.refresh_choices(book);
        if let State::There { device, .. } = &self.state {
            self.effects.push(Effect::Exchange(device.clone()));
        }
    }

    /// The changes of another device arrived.
    pub fn merged(&mut self, merged: &Merged) {
        for book in &merged.books {
            self.refresh_choices(book);
        }
        if merged.tracks {
            self.effects.push(Effect::Tracks);
        }
    }

    fn refresh_choices(&mut self, book: &BookId) {
        let open = match &self.state {
            State::Serving { open, .. } => open.as_ref().map(|(book, _)| book),
            _ => self.own.as_ref().map(|own| &own.book),
        };
        if open == Some(book) {
            self.effects.push(Effect::Choices(book.clone()));
        }
    }

    /// The person pressed a button of the player.
    pub fn press(&mut self, press: Press) {
        match &mut self.state {
            State::There { link, .. } => {
                // Without a connection the button does nothing. The interface says so.
                if let Link::Up(line) = link {
                    self.effects
                        .push(Effect::Send(line.id, Message::Pressed(press)));
                }
                return;
            }
            State::Here(ended) if press == Press::Music(true) => *ended = None,
            // From now on, the music of this device says whether the person wants it.
            State::Joining { is_on, .. } if matches!(press, Press::Music(_)) => *is_on = false,
            _ => {}
        }
        self.press_here(press);
    }

    fn press_here(&mut self, press: Press) {
        self.effects
            .push(press.input().map_or(Effect::Youtube, Effect::Session));
    }

    /// The person wants to hear a track of this device now.
    pub fn listen(&mut self, track: TrackId) {
        if !matches!(self.state, State::There { .. }) {
            self.effects.push(Effect::Session(Input::Listen(track)));
        }
    }

    /// The person chose the device that plays. `replaces` says that they know that it is busy.
    pub fn play_on(&mut self, device: DeviceId, replaces: bool, token: Token) {
        let is_on = match &self.state {
            State::There { device: there, .. } | State::Joining { device: there, .. }
                if *there == device =>
            {
                return;
            }
            State::There { view, .. } => view.as_deref().is_some_and(is_on),
            State::Joining { is_on, .. } => *is_on,
            State::Here(Some(ended)) => ended.is_on,
            // The music of this device says it when the other one answers.
            State::Serving { .. } | State::Here(None) => false,
        };
        self.leave(End::Taken);
        // A new session there ends the old one.
        if self
            .farewell
            .as_ref()
            .is_some_and(|old| old.device == device)
        {
            self.forget_farewell();
        }
        let line = self.call(&device, true);
        self.state = State::Joining {
            device,
            token,
            manner: if replaces {
                Manner::Replace
            } else {
                Manner::Asked
            },
            line,
            until: None,
            is_on,
        };
    }

    /// The person wants the music on this device, for the book that is open here.
    pub fn play_here(&mut self) {
        let is_on = match &self.state {
            State::There { view, .. } => view.as_deref().is_some_and(is_on),
            State::Serving { .. } => self.own.is_some(),
            // After a lost connection, only this button starts the music here.
            State::Here(ended) => ended.is_some() && self.own.is_some(),
            State::Joining { is_on, .. } => *is_on,
        };
        self.leave(End::Taken);
        if is_on {
            self.effects.push(Effect::Session(Input::Music(true)));
        }
    }

    /// The person read why the music does not play on the other device.
    pub fn dismiss(&mut self) {
        if let State::Here(ended) = &mut self.state {
            *ended = None;
        }
    }

    /// Ends what this device does with another one, and goes back to its own book.
    fn leave(&mut self, end: End) {
        match std::mem::replace(&mut self.state, State::Here(None)) {
            State::Here(_) => {}
            State::Joining { line, .. } => self.effects.push(Effect::Hang(line)),
            State::There {
                device,
                token,
                heard,
                link,
                ..
            } => {
                if let Link::Up(line) = link {
                    self.effects.push(Effect::Send(line.id, Message::Leave));
                    self.effects.push(Effect::Hang(line.id));
                } else {
                    self.forget_farewell();
                    self.farewell = Some(Farewell {
                        device,
                        token,
                        link,
                        until: heard + self.times.lost,
                    });
                }
            }
            State::Serving { line, .. } => {
                if let Some(line) = line {
                    self.effects.push(Effect::Send(line.id, Message::Over(end)));
                    self.effects.push(Effect::Hang(line.id));
                }
                self.give_back();
            }
        }
    }

    /// The music of this device follows its own book again. It waits for the person to turn it on.
    fn give_back(&mut self) {
        self.effects.push(Effect::Session(Input::Music(false)));
        self.effects.push(Effect::Session(Input::Closed));
        let Some(own) = &self.own else { return };
        self.effects.push(Effect::Open {
            book: own.book.clone(),
            sections: own.sections.clone(),
        });
        let rest: Vec<Read> = own.rest().cloned().collect();
        for read in rest {
            self.tell_session(read);
        }
    }

    fn new_line(&mut self) -> LineId {
        self.last_line += 1;
        self.last_line
    }

    fn call(&mut self, device: &DeviceId, is_first: bool) -> LineId {
        let line = self.new_line();
        self.effects.push(Effect::Call {
            line,
            device: device.clone(),
            is_first,
        });
        line
    }

    /// A call of this device ended with a connection, or without one.
    pub fn called(&mut self, now: Instant, line: LineId, result: Result<(), Trouble>) {
        if let Some(farewell) = &mut self.farewell
            && farewell.link.is_calling(line)
        {
            match result {
                Ok(()) => {
                    let start = Message::Start {
                        token: farewell.token,
                        manner: Manner::Again,
                    };
                    self.effects.push(Effect::Send(line, start));
                }
                Err(Trouble::Unpaired) => self.farewell = None,
                Err(_) => farewell.link = Link::Resting(now + self.times.pause),
            }
            return;
        }
        match (&mut self.state, result) {
            (
                State::Joining {
                    line: own,
                    token,
                    manner,
                    until,
                    ..
                },
                Ok(()),
            ) if *own == line => {
                *until = Some(now + self.times.answer);
                let (token, manner) = (*token, *manner);
                self.effects
                    .push(Effect::Send(line, Message::Start { token, manner }));
            }
            (State::Joining { line: own, .. }, Err(trouble)) if *own == line => {
                self.stop(Why::Failed(trouble))
            }
            (
                State::There {
                    link: Link::Calling(own),
                    token,
                    ..
                },
                Ok(()),
            ) if *own == line => {
                let start = Message::Start {
                    token: *token,
                    manner: Manner::Again,
                };
                self.effects.push(Effect::Send(line, start));
            }
            (
                State::There {
                    link: Link::Calling(own),
                    ..
                },
                Err(Trouble::Unpaired),
            ) if *own == line => self.stop(Why::Failed(Trouble::Unpaired)),
            (State::There { link, .. }, Err(_)) if link.is_calling(line) => {
                *link = Link::Resting(now + self.times.pause);
            }
            // The person did something else in the meantime.
            (_, Ok(())) => self.effects.push(Effect::Hang(line)),
            (_, Err(_)) => {}
        }
    }

    /// The other device does not play for this one any more. Nothing starts here alone, because
    /// both could sound at the same time.
    fn stop(&mut self, why: Why) {
        let (device, is_on) = match &self.state {
            State::Joining { device, is_on, .. } => (device, *is_on),
            State::There { device, view, .. } => (device, view.as_deref().is_some_and(is_on)),
            State::Here(_) | State::Serving { .. } => return,
        };
        let notice = Notice {
            device: device.clone(),
            why,
        };
        self.state = State::Here(Some(Ended { notice, is_on }));
    }

    /// Another device called. Says the number of its connection.
    pub fn visit(&mut self, now: Instant, device: DeviceId) -> LineId {
        while self.waiting.len() >= MOST_WAITING
            && let Some((line, _)) = self.waiting.pop_first()
        {
            self.effects.push(Effect::Hang(line));
        }
        let line = self.new_line();
        self.waiting.insert(line, (device, now));
        line
    }

    /// The other side of a connection said something.
    pub fn heard(&mut self, now: Instant, line: LineId, message: Message) {
        if let Some((device, _)) = self.waiting.remove(&line) {
            match message {
                Message::Start { token, manner } => self.start(now, line, device, token, manner),
                _ => self.effects.push(Effect::Hang(line)),
            }
            return;
        }
        if let Some(farewell) = &self.farewell
            && farewell.link.is_calling(line)
        {
            // Any other answer says that it does not play for this device any more.
            if matches!(message, Message::Welcome { .. }) {
                self.effects.push(Effect::Send(line, Message::Leave));
            }
            self.forget_farewell();
            return;
        }
        match &mut self.state {
            State::Joining { line: own, .. } if *own == line => self.answered(now, line, message),
            State::There { link, .. } if link.is_calling(line) || link.is_up(line) => {
                self.answered(now, line, message);
            }
            State::Serving {
                line: Some(own),
                heard,
                ..
            } if own.id == line => {
                *heard = now;
                self.serve(message);
            }
            // The last words of an old connection.
            _ => {}
        }
    }

    /// The device that plays said something to this one, which reads.
    fn answered(&mut self, now: Instant, line: LineId, message: Message) {
        let is_open = match &self.state {
            State::Joining { .. } => false,
            State::There { link, .. } => matches!(link, Link::Up(_)),
            _ => return,
        };
        match message {
            Message::Welcome { book, .. } if !is_open => self.enter(now, line, book.as_ref()),
            Message::Busy if !is_open => {
                self.effects.push(Effect::Hang(line));
                self.stop(Why::Busy);
            }
            Message::Unknown if !is_open => {
                self.effects.push(Effect::Hang(line));
                self.stop(Why::Lost);
            }
            Message::Plays(new) if is_open && (0.0..=1.0).contains(&new.volume) => {
                if let State::There { heard, view, .. } = &mut self.state {
                    *heard = now;
                    *view = Some(new);
                }
            }
            Message::Alive if is_open => {
                if let State::There { heard, .. } = &mut self.state {
                    *heard = now;
                }
            }
            Message::Over(end) => {
                self.effects.push(Effect::Hang(line));
                let why = match end {
                    End::Taken => Why::Taken,
                    End::Unpaired => Why::Failed(Trouble::Unpaired),
                    End::Failed => Why::Failed(Trouble::Failed),
                };
                self.stop(why);
            }
            _ => {
                self.effects.push(Effect::Hang(line));
                self.stop(Why::Failed(Trouble::Failed));
            }
        }
    }

    /// The other device plays for this one now. It has this book already, if the connection only
    /// broke for a moment. Then the book does not open again, because that would start the music
    /// from the beginning.
    fn enter(&mut self, now: Instant, line: LineId, book: Option<&BookId>) {
        let mut turns_on = false;
        if let State::Joining {
            device,
            token,
            is_on,
            ..
        } = &self.state
        {
            turns_on = *is_on || self.is_on_here();
            self.state = State::There {
                device: device.clone(),
                token: *token,
                heard: now,
                link: Link::Calling(line),
                view: None,
            };
            // First the silence here, and then the music there.
            self.effects.push(Effect::Session(Input::Music(false)));
        }
        if let State::There { heard, link, .. } = &mut self.state {
            *heard = now;
            *link = Link::Up(Line {
                id: line,
                beat: now + self.times.beat,
            });
        }
        let mut messages = Vec::new();
        match &self.own {
            Some(own) => {
                if book != Some(&own.book) {
                    messages.push(Message::Opened {
                        book: own.book.clone(),
                        sections: own.sections.clone(),
                    });
                }
                messages.extend(own.rest().filter_map(|read| read.message(&own.sections)));
            }
            None if book.is_some() => messages.push(Message::Closed),
            None => {}
        }
        if turns_on {
            messages.push(Message::Pressed(Press::Music(true)));
        }
        let send = |message| Effect::Send(line, message);
        self.effects.extend(messages.into_iter().map(send));
    }

    fn is_on_here(&self) -> bool {
        is_on(&self.local)
    }

    /// Another device wants to use the music of this one.
    fn start(
        &mut self,
        now: Instant,
        line: LineId,
        device: DeviceId,
        token: Token,
        manner: Manner,
    ) {
        let new = Line {
            id: line,
            beat: now + self.times.beat,
        };
        let is_free = match &mut self.state {
            State::Serving {
                device: served,
                token: known,
                heard,
                line: own,
                open,
                is_gone,
            } if *served == device && *known == token => {
                if let Some(old) = own.replace(new) {
                    self.effects.push(Effect::Hang(old.id));
                }
                *heard = now;
                *is_gone = false;
                let welcome = Message::Welcome {
                    is_new: false,
                    book: open.as_ref().map(|(book, _)| book.clone()),
                };
                self.effects.push(Effect::Send(line, welcome));
                self.report();
                return;
            }
            // The app of that device started again.
            State::Serving {
                device: served,
                is_gone,
                ..
            } => *served == device || *is_gone,
            State::Here(_) => self.own.is_none() || !is_on(&self.local),
            State::Joining { .. } | State::There { .. } => false,
        };
        let refusal = match manner {
            Manner::Again => Some(Message::Unknown),
            Manner::Asked if !is_free => Some(Message::Busy),
            Manner::Asked | Manner::Replace => None,
        };
        if let Some(refusal) = refusal {
            self.effects.push(Effect::Send(line, refusal));
            self.effects.push(Effect::Hang(line));
            return;
        }
        self.take_over(new, now, device, token);
    }

    fn take_over(&mut self, line: Line, now: Instant, device: DeviceId, token: Token) {
        match &self.state {
            // Its own book does not have to come back in between.
            State::Serving { line: old, .. } => {
                if let Some(old) = old {
                    self.effects
                        .push(Effect::Send(old.id, Message::Over(End::Taken)));
                    self.effects.push(Effect::Hang(old.id));
                }
            }
            _ => self.leave(End::Taken),
        }
        self.effects.push(Effect::Session(Input::Music(false)));
        self.effects.push(Effect::Session(Input::Closed));
        self.state = State::Serving {
            device,
            token,
            heard: now,
            line: Some(line),
            open: None,
            is_gone: false,
        };
        let welcome = Message::Welcome {
            is_new: true,
            book: None,
        };
        self.effects.push(Effect::Send(line.id, welcome));
    }

    /// The device that reads said something to this one, which plays.
    fn serve(&mut self, message: Message) {
        let State::Serving { open, is_gone, .. } = &mut self.state else {
            return;
        };
        let sections = open.as_ref().map_or(&[][..], |(_, sections)| sections);
        if !message.is_sound(sections) {
            self.leave(End::Failed);
            return;
        }
        // Whatever it says, somebody is there again.
        *is_gone = false;
        let book = open.as_ref().map(|(book, _)| book.clone());
        let read = match (message, book) {
            (Message::Opened { book, sections }, _) => {
                *open = Some((book.clone(), sections.clone()));
                Read::Opened { book, sections }
            }
            (Message::Closed, _) => {
                *open = None;
                Read::Closed
            }
            (Message::Cues { sheet, complete }, Some(book)) => Read::Cues {
                book,
                sheet,
                complete,
            },
            (Message::Characters(people), Some(book)) => Read::Characters {
                book,
                characters: Some(
                    people
                        .into_iter()
                        .map(|person| person.character())
                        .collect(),
                ),
            },
            (Message::Shown { start, end }, Some(book)) => Read::Shown { book, start, end },
            (Message::Pressed(press), _) => return self.press_here(press),
            (Message::Leave, _) => return self.leave(End::Taken),
            _ => return,
        };
        self.tell_session(read);
    }

    /// A connection ended.
    pub fn broken(&mut self, now: Instant, line: LineId) {
        self.waiting.remove(&line);
        if let Some(farewell) = &mut self.farewell
            && farewell.link.is_calling(line)
        {
            farewell.link = Link::Resting(now + self.times.pause);
            return;
        }
        match &mut self.state {
            State::Joining { line: own, .. } if *own == line => {
                self.stop(Why::Failed(Trouble::Away));
            }
            State::There { link, .. } => match link {
                Link::Up(own) if own.id == line => self.call_again(),
                Link::Calling(own) if *own == line => {
                    *link = Link::Resting(now + self.times.pause);
                }
                _ => {}
            },
            State::Serving { line: own, .. } if own.is_some_and(|own| own.id == line) => {
                *own = None;
            }
            _ => {}
        }
    }

    fn call_again(&mut self) {
        let State::There { device, .. } = &self.state else {
            return;
        };
        let device = device.clone();
        let line = self.call(&device, false);
        if let State::There { link, .. } = &mut self.state {
            *link = Link::Calling(line);
        }
    }

    /// Stops trying to say the last word.
    fn forget_farewell(&mut self) {
        if let Some(farewell) = self.farewell.take()
            && let Link::Calling(line) = farewell.link
        {
            self.effects.push(Effect::Hang(line));
        }
    }

    /// The person does not trust a device any more.
    pub fn removed(&mut self, device: &DeviceId) {
        let lines: Vec<LineId> = self
            .waiting
            .iter()
            .filter(|(_, (waiting, _))| waiting == device)
            .map(|(line, _)| *line)
            .collect();
        for line in lines {
            self.waiting.remove(&line);
            self.effects.push(Effect::Hang(line));
        }
        if self
            .farewell
            .as_ref()
            .is_some_and(|old| old.device == *device)
        {
            self.forget_farewell();
        }
        match &self.state {
            State::Joining { device: with, .. }
            | State::There { device: with, .. }
            | State::Serving { device: with, .. }
                if with == device =>
            {
                self.leave(End::Unpaired);
            }
            State::Here(Some(ended)) if ended.notice.device == *device => {
                self.state = State::Here(None);
            }
            _ => {}
        }
    }

    /// The music of this device does something else.
    pub fn changed(&mut self, view: View) {
        self.local = view;
        self.report();
        self.end_when_silent();
    }

    /// Tells the device that reads what plays here.
    fn report(&mut self) {
        let State::Serving {
            line: Some(line),
            open,
            ..
        } = &self.state
        else {
            return;
        };
        let book = self.local.book.as_ref().map(|book| &book.id);
        // Until the music follows the new book, it says things about the one before.
        if book != open.as_ref().map(|(book, _)| book) {
            return;
        }
        let view = View {
            // With the same book open on both devices, this can still be a name of the one here.
            theme: None,
            ..self.local.clone()
        };
        self.effects
            .push(Effect::Send(line.id, Message::Plays(Box::new(view))));
    }

    /// After the last track of a device that did not come back, this one is free.
    fn end_when_silent(&mut self) {
        let is_playing = matches!(self.local.status, Status::Playing(_) | Status::Planned(_));
        if matches!(self.state, State::Serving { is_gone: true, .. }) && !is_playing {
            self.leave(End::Taken);
        }
    }

    /// When [`Core::tick`] has something to do.
    pub fn wake(&self) -> Option<Instant> {
        let times = &self.times;
        let mut wakes: Vec<Instant> = self
            .waiting
            .values()
            .map(|(_, since)| *since + times.answer)
            .collect();
        if let Some(farewell) = &self.farewell {
            wakes.push(farewell.until);
            if let Link::Resting(until) = farewell.link {
                wakes.push(until);
            }
        }
        match &self.state {
            State::Here(_) => {}
            State::Joining { until, .. } => wakes.extend(*until),
            State::There { heard, link, .. } => {
                wakes.push(*heard + times.lost);
                match link {
                    Link::Up(line) => wakes.extend([line.beat, *heard + times.silence]),
                    Link::Calling(_) => {}
                    Link::Resting(until) => wakes.push(*until),
                }
            }
            State::Serving {
                heard,
                line,
                is_gone,
                ..
            } => {
                if let Some(line) = line {
                    wakes.extend([line.beat, *heard + times.silence]);
                }
                if !is_gone {
                    wakes.push(*heard + times.lost);
                }
            }
        }
        wakes.into_iter().min()
    }

    /// Does what the time asks for.
    pub fn tick(&mut self, now: Instant) {
        let times = self.times;
        let late: Vec<LineId> = self
            .waiting
            .iter()
            .filter(|(_, (_, since))| *since + times.answer <= now)
            .map(|(line, _)| *line)
            .collect();
        for line in late {
            self.waiting.remove(&line);
            self.effects.push(Effect::Hang(line));
        }
        self.say_goodbye(now);
        match &mut self.state {
            State::Here(_) => {}
            State::Joining { line, until, .. } => {
                if until.is_some_and(|until| until <= now) {
                    self.effects.push(Effect::Hang(*line));
                    self.stop(Why::Failed(Trouble::Away));
                }
            }
            State::There { heard, link, .. } => {
                let is_lost = *heard + times.lost <= now;
                let is_silent = *heard + times.silence <= now;
                match link {
                    Link::Up(line) if is_lost || is_silent => {
                        self.effects.push(Effect::Hang(line.id));
                        if !is_lost {
                            self.call_again();
                            return;
                        }
                    }
                    Link::Up(line) => beat(line, now, times, &mut self.effects),
                    Link::Calling(line) if is_lost => self.effects.push(Effect::Hang(*line)),
                    Link::Resting(until) if !is_lost && *until <= now => {
                        self.call_again();
                        return;
                    }
                    Link::Calling(_) | Link::Resting(_) => {}
                }
                if is_lost {
                    self.stop(Why::Lost);
                }
            }
            State::Serving {
                heard,
                line,
                is_gone,
                ..
            } => {
                if let Some(up) = line {
                    if *heard + times.silence <= now {
                        self.effects.push(Effect::Hang(up.id));
                        *line = None;
                    } else {
                        beat(up, now, times, &mut self.effects);
                    }
                }
                if !*is_gone && *heard + times.lost <= now {
                    *is_gone = true;
                    self.effects.push(Effect::Session(Input::Gone));
                    self.end_when_silent();
                }
            }
        }
    }

    /// Calls the device that still plays, until it is too late to matter.
    fn say_goodbye(&mut self, now: Instant) {
        let Some(farewell) = &self.farewell else {
            return;
        };
        if farewell.until <= now {
            self.forget_farewell();
            return;
        }
        if matches!(farewell.link, Link::Resting(until) if until <= now) {
            let device = farewell.device.clone();
            let link = Link::Calling(self.call(&device, false));
            if let Some(farewell) = &mut self.farewell {
                farewell.link = link;
            }
        }
    }

    /// Where the music plays, for the person.
    pub fn place(&self) -> Place {
        match &self.state {
            State::Here(ended) => Place::Here {
                notice: ended.as_ref().map(|ended| ended.notice.clone()),
            },
            State::Joining { device, .. } => Place::Joining {
                device: device.clone(),
            },
            State::There { device, link, .. } => Place::There {
                device: device.clone(),
                is_connected: matches!(link, Link::Up(_)),
            },
            State::Serving { device, line, .. } => Place::Serving {
                device: device.clone(),
                is_connected: line.is_some(),
            },
        }
    }

    /// What the person sees of the player. The place says whose theme plays, when only this device
    /// knows the name.
    pub fn player(&self) -> (View, Option<Locator>) {
        let State::There {
            view: Some(view), ..
        } = &self.state
        else {
            return (self.local.clone(), None);
        };
        let mut shown = View::clone(view);
        shown.theme = None;
        shown.book = match (&self.local.book, shown.book) {
            (Some(own), Some(there)) if own.id == there.id => {
                let mut book = there;
                book.style = own.style;
                book.lyrics = own.lyrics;
                book.revision = own.revision;
                Some(book)
            }
            (own, _) => own.clone(),
        };
        let place = shown.theme_place;
        (shown, place)
    }
}

/// Says that this device is there, when it is time.
fn beat(line: &mut Line, now: Instant, times: Times, effects: &mut Vec<Effect>) {
    if line.beat <= now {
        line.beat = now + times.beat;
        effects.push(Effect::Send(line.id, Message::Alive));
    }
}

#[cfg(test)]
mod tests;
