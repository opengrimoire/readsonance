use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use readsonance_director::{Change, PlayId, Signal};
use readsonance_music::sound::SoundError;

use crate::engine::{Engine, Frame};
use crate::feed::FileFeed;
use crate::level::gain_for;
use crate::output::{Device, Lost, Output, OutputError, Tap};

/// The sound that waits for the device is `CHUNKS` times `CHUNK`. It is long enough for a busy
/// computer and short enough for a pause that feels immediate.
const CHUNKS: usize = 5;
const CHUNK: Duration = Duration::from_millis(30);
/// How often a track that opens is checked.
const OPENING: Duration = Duration::from_millis(20);
/// How long the output stays open without sound. Then the device can sleep.
const LINGER: Duration = Duration::from_secs(3);
/// An output that goes away sooner than this after it opened does not work.
const UNSTABLE: Duration = Duration::from_secs(1);
/// Messages that can wait for the player.
const MESSAGES: usize = 64;

/// A file to play.
#[derive(Clone, Debug)]
pub struct Request {
    /// The number of this play.
    pub play: PlayId,
    /// The file.
    pub path: PathBuf,
    /// Where it starts.
    pub from: Duration,
    /// Its loudness in LUFS, if the analysis heard it.
    pub volume: Option<f32>,
    /// How it follows the track before it.
    pub change: Change,
}

/// What the player says.
#[derive(Debug)]
pub enum Report {
    /// Something happened to a track.
    Signal(PlayId, Signal),
    /// Why a file does not work. A signal follows when its last sound played.
    Broken(PlayId, SoundError),
    /// Whether the device can play sound. It says so when that changes, and after each
    /// [`FilePlayer::check_output`].
    Output(Result<(), OutputError>),
}

pub(crate) enum Message {
    Play(Request),
    Pause(PlayId),
    Resume(PlayId),
    Stop(PlayId),
    Volume(f32),
    Check,
    Broken(PlayId, SoundError),
    /// The output with this number played a chunk and gives its memory back.
    Used(u64, Vec<f32>),
    /// The output with this number went away.
    Lost(u64),
    Quit,
}

/// Plays files, one after another, on its own thread. It stops when it is dropped.
pub struct FilePlayer {
    messages: SyncSender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl FilePlayer {
    /// Starts the player. It opens the output only when it needs it.
    ///
    /// # Errors
    ///
    /// The system gives no thread.
    pub fn start(
        output: impl Output,
        report: impl FnMut(Report) + Send + 'static,
    ) -> io::Result<Self> {
        let (messages, received) = sync_channel(MESSAGES);
        let sender = messages.clone();
        let thread = thread::Builder::new()
            .name("music-player".to_owned())
            .spawn(move || {
                Player {
                    output,
                    report,
                    messages: sender,
                    engine: Engine::new(0, 1.0),
                    current: None,
                    volume: 1.0,
                    open: None,
                    opened: 0,
                    is_there: true,
                }
                .run(&received);
            })?;
        Ok(Self {
            messages,
            thread: Some(thread),
        })
    }

    /// Plays a file. The track before it fades out when the new one has sound.
    pub fn play(&self, request: Request) {
        self.send(Message::Play(request));
    }

    /// Pauses a track. It does nothing for a track that is not the current one.
    pub fn pause(&self, play: PlayId) {
        self.send(Message::Pause(play));
    }

    /// Continues a track.
    pub fn resume(&self, play: PlayId) {
        self.send(Message::Resume(play));
    }

    /// Fades a track out.
    pub fn stop(&self, play: PlayId) {
        self.send(Message::Stop(play));
    }

    /// Sets the volume of the music, from 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.send(Message::Volume(volume));
    }

    /// Tries the output again, for example after the person connects headphones.
    pub fn check_output(&self) {
        self.send(Message::Check);
    }

    fn send(&self, message: Message) {
        // The thread ends only with this value.
        let _ = self.messages.send(message);
    }
}

impl Drop for FilePlayer {
    fn drop(&mut self) {
        self.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            // A panic already said what happened.
            let _ = thread.join();
        }
    }
}

struct Player<O, R> {
    output: O,
    report: R,
    messages: SyncSender<Message>,
    engine: Engine<FileFeed>,
    /// The last file that the director asked for, to start it again on another output.
    current: Option<Request>,
    volume: f32,
    open: Option<Open>,
    /// How many outputs were opened. It is the number of the last one.
    opened: u64,
    /// Whether the last output worked.
    is_there: bool,
}

struct Open {
    channels: usize,
    since: Instant,
    chunks: SyncSender<Vec<f32>>,
    free: Vec<Vec<f32>>,
    /// When it became silent.
    silent: Option<Instant>,
    /// Closes the output at the end.
    _device: Box<dyn Device>,
}

impl<O: Output, R: FnMut(Report)> Player<O, R> {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = match self.patience() {
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(time) => messages.recv_timeout(time),
            };
            match message {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(message) => self.obey(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.work();
        }
    }

    /// How long it can sleep. While a track sounds, the output wakes it, and without music
    /// nothing does.
    fn patience(&self) -> Option<Duration> {
        if !self.engine.is_silent() {
            return None;
        }
        if !self.engine.is_empty() && !self.engine.is_paused() {
            return Some(OPENING);
        }
        let silent = self.open.as_ref()?.silent?;
        Some(LINGER.saturating_sub(silent.elapsed()))
    }

    fn obey(&mut self, message: Message) {
        match message {
            Message::Play(request) => {
                if self.has_output() {
                    self.start(request);
                }
            }
            Message::Pause(play) => self.engine.pause(play),
            Message::Resume(play) => {
                if self.has_output() {
                    self.engine.resume(play);
                }
            }
            Message::Stop(play) => self.engine.stop(play),
            Message::Volume(volume) => {
                self.volume = volume;
                self.engine.set_volume(volume);
            }
            Message::Check => {
                self.is_there = false;
                self.has_output();
            }
            Message::Broken(play, error) => (self.report)(Report::Broken(play, error)),
            Message::Used(device, chunk) => {
                if device == self.opened
                    && let Some(open) = &mut self.open
                {
                    open.free.push(chunk);
                }
            }
            Message::Lost(device) => {
                if device == self.opened {
                    self.replace_output();
                }
            }
            Message::Quit => {}
        }
    }

    fn start(&mut self, request: Request) {
        let (play, messages) = (request.play, self.messages.clone());
        let feed = FileFeed::open(
            request.path.clone(),
            request.from,
            self.engine.rate(),
            move |error| {
                // The player may be gone.
                let _ = messages.send(Message::Broken(play, error));
            },
        );
        self.engine.play(
            play,
            feed,
            gain_for(request.volume),
            !request.from.is_zero(),
            request.change,
        );
        self.current = Some(request);
    }

    /// Opens the output if it is closed. Without one, the music stops and the director hears it.
    fn has_output(&mut self) -> bool {
        if self.open.is_some() {
            self.tell_output(Ok(()));
            return true;
        }
        self.opened += 1;
        let lost = Lost {
            device: self.opened,
            messages: self.messages.clone(),
        };
        // A panic in a library of the system must not end this thread, because the director would
        // wait for a track that never sounds.
        let opened = catch_unwind(AssertUnwindSafe(|| self.output.open(lost)))
            .unwrap_or_else(|_| Err(OutputError("it failed while it opened".to_owned())));
        let mut device = match opened {
            Ok(device) => device,
            Err(error) => {
                self.engine = Engine::new(0, self.volume);
                self.current = None;
                self.tell_output(Err(error));
                return false;
            }
        };
        let (rate, channels) = (device.rate(), device.channels());
        // It has room for every chunk, so the player never waits here.
        let (chunks, received) = sync_channel(CHUNKS);
        device.play(Tap {
            device: self.opened,
            channels,
            chunks: received,
            messages: self.messages.clone(),
            chunk: Vec::new(),
            place: 0,
            silent: 0,
        });
        self.open = Some(Open {
            channels,
            since: Instant::now(),
            chunks,
            free: vec![Vec::new(); CHUNKS],
            silent: None,
            _device: device,
        });
        if rate != self.engine.rate() {
            self.change_rate(rate);
        }
        self.tell_output(Ok(()));
        true
    }

    fn tell_output(&mut self, result: Result<(), OutputError>) {
        if result.is_ok() != self.is_there || result.is_err() {
            self.is_there = result.is_ok();
            (self.report)(Report::Output(result));
        }
    }

    /// Continues the current track at another rate. The tracks that were leaving end here.
    fn change_rate(&mut self, rate: u32) {
        let place = self.engine.current();
        self.engine = Engine::new(rate, self.volume);
        if let Some((play, played)) = place
            && let Some(mut request) = self.current.take()
            && request.play == play
        {
            request.from += played;
            self.start(request);
        }
    }

    fn replace_output(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let is_unstable = open.since.elapsed() < UNSTABLE;
        drop(open);
        if self.engine.is_empty() || self.engine.is_paused() {
            // The next track opens the new one.
            return;
        }
        if is_unstable {
            self.engine = Engine::new(0, self.volume);
            self.current = None;
            self.tell_output(Err(OutputError("it closed at once".to_owned())));
        } else {
            self.has_output();
        }
    }

    /// Gives sound to the output and signals to the director.
    fn work(&mut self) {
        self.engine.prepare();
        let frames = (f64::from(self.engine.rate()) * CHUNK.as_secs_f64()) as usize;
        if let Some(open) = &mut self.open {
            while !self.engine.is_silent()
                && let Some(mut chunk) = open.free.pop()
            {
                let mut sound = vec![[0.0; 2]; frames];
                self.engine.mix(&mut sound);
                arrange(&sound, open.channels, &mut chunk);
                if open.chunks.try_send(chunk).is_err() {
                    break;
                }
            }
            if self.engine.is_silent() {
                let since = *open.silent.get_or_insert_with(Instant::now);
                let is_opening = !self.engine.is_empty() && !self.engine.is_paused();
                if since.elapsed() >= LINGER && !is_opening {
                    self.open = None;
                }
            } else {
                open.silent = None;
            }
        }
        for (play, signal) in self.engine.take_signals() {
            (self.report)(Report::Signal(play, signal));
        }
    }
}

/// Puts stereo sound in the channels of a device. The ones after the first two stay silent.
fn arrange(sound: &[Frame], channels: usize, chunk: &mut Vec<f32>) {
    chunk.clear();
    for [left, right] in sound {
        match channels {
            0 => {}
            1 => chunk.push((left + right) / 2.0),
            _ => {
                chunk.extend([*left, *right]);
                chunk.extend(std::iter::repeat_n(0.0, channels - 2));
            }
        }
    }
}
