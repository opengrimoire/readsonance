//! The music that is not analyzed, and the track that is in work.

use std::collections::{HashMap, HashSet};

use readsonance_director::{Weights, fit};
use readsonance_library::{Library, LibraryError, UnheardFile};
use readsonance_models::ModelError;
use readsonance_music::folder::FileProblem;
use readsonance_music::sound::{Fingerprinting, Hearing, Listening, SoundError, SoundId};
use readsonance_music::vocabulary::{Tags, Vocals};
use readsonance_music::{SoundVector, TrackAnalysis, WINDOWS};

use crate::{AnalysisError, SoundListener};

/// How much each analyzed track of an album delays the next one. An album has tracks for different
/// scenes, but all the albums together have more.
const ALBUM_DELAY: f32 = 0.1;

/// The tracks to analyze, and how many there are.
#[derive(Default)]
pub(crate) struct Queue {
    files: Vec<UnheardFile>,
    /// All the tracks of the person.
    tracks: u32,
    heard: u32,
    /// The analyzed tracks of each album since the app started.
    albums: HashMap<Option<String>, u8>,
    piece: Option<Piece>,
}

/// A track in work.
struct Piece {
    file: UnheardFile,
    stage: Stage,
}

enum Stage {
    /// Reads the sound data without decoding, to know if another file had the same.
    Print(Box<Fingerprinting>),
    /// Decodes the track.
    Hear(SoundId, Box<Hearing>),
    /// Gives the windows to the model.
    Encode(SoundId, Listening, Vec<Vec<f32>>),
}

/// What one step did.
enum Progress {
    Continue(Stage),
    /// The track needs no more work.
    Heard,
}

/// Why a step cannot finish its track.
enum Obstacle {
    /// Only this file has a problem.
    File(SoundError),
    /// Nothing can continue.
    Analysis(AnalysisError),
}

impl From<SoundError> for Obstacle {
    fn from(error: SoundError) -> Self {
        Self::File(error)
    }
}

impl From<LibraryError> for Obstacle {
    fn from(error: LibraryError) -> Self {
        Self::Analysis(error.into())
    }
}

impl From<ModelError> for Obstacle {
    fn from(error: ModelError) -> Self {
        Self::Analysis(error.into())
    }
}

impl Queue {
    /// Reads the list again. A track in work continues if it is still there.
    pub(crate) async fn load(&mut self, library: &Library) -> Result<(), AnalysisError> {
        // A scan can add tracks between the two. In this order, they never look finished.
        let count = library.music_count().await?;
        let files = library.unheard_files().await?;
        let waiting: HashSet<i64> = files.iter().map(|file| file.file).collect();
        self.files = files;
        self.tracks = count.tracks;
        self.heard = count.heard;
        if let Some(piece) = self.piece.take()
            && waiting.contains(&piece.file.file)
        {
            self.files.retain(|file| file.file != piece.file.file);
            self.piece = Some(piece);
        }
        Ok(())
    }

    pub(crate) fn has_tracks(&self) -> bool {
        self.tracks > 0
    }

    pub(crate) fn is_done(&self) -> bool {
        self.piece.is_none() && self.files.is_empty()
    }

    /// How many tracks are analyzed.
    pub(crate) fn heard(&self) -> u32 {
        self.heard
    }

    /// The part of the tracks that is analyzed, from 0 to 1.
    pub(crate) fn done(&self) -> f32 {
        if self.tracks == 0 {
            return 1.0;
        }
        (self.heard as f32 / self.tracks as f32).min(1.0)
    }

    /// Does a small part of the work. `scenes` are the next ones of the book, and `model` opens the
    /// model when a track needs it.
    pub(crate) async fn step<'model, Listener: SoundListener + 'model>(
        &mut self,
        library: &Library,
        scenes: &[Tags],
        model: impl FnOnce() -> Result<&'model mut Listener, ModelError>,
    ) -> Result<(), AnalysisError> {
        let piece = match self.piece.take() {
            Some(piece) => piece,
            None => {
                let Some(file) = self.next(scenes) else {
                    return Ok(());
                };
                match Fingerprinting::open(&file.path) {
                    Ok(print) => Piece {
                        file,
                        stage: Stage::Print(Box::new(print)),
                    },
                    Err(error) => return refuse(library, &file, &error).await,
                }
            }
        };
        let Piece { file, stage } = piece;
        match advance(library, &file, stage, model).await {
            Ok(Progress::Continue(stage)) => self.piece = Some(Piece { file, stage }),
            Ok(Progress::Heard) => {
                self.heard += 1;
                let album = self.albums.entry(file.album).or_default();
                *album = album.saturating_add(1);
            }
            Err(Obstacle::File(error)) => refuse(library, &file, &error).await?,
            Err(Obstacle::Analysis(error)) => {
                // The next try starts this track again.
                self.files.push(file);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Takes the track that the next scenes probably need. Songs and speech do not play by
    /// default, so they are the last ones.
    fn next(&mut self, scenes: &[Tags]) -> Option<UnheardFile> {
        let weights = Weights::default();
        let urgency = |file: &UnheardFile| {
            let has_words = matches!(file.vocals, Some(Vocals::Lyrics | Vocals::Speech));
            let fits = scenes
                .iter()
                .map(|scene| fit(scene, &file.tags, &weights).score)
                .fold(0.0, f32::max);
            let album = self.albums.get(&file.album).copied().unwrap_or(0);
            (!has_words, fits - ALBUM_DELAY * f32::from(album))
        };
        let (index, _) = self
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (index, urgency(file)))
            .reduce(|best, other| {
                let order = other.1.0.cmp(&best.1.0);
                if order.then(other.1.1.total_cmp(&best.1.1)).is_gt() {
                    other
                } else {
                    best
                }
            })?;
        Some(self.files.remove(index))
    }
}

async fn advance<'model, Listener: SoundListener + 'model>(
    library: &Library,
    file: &UnheardFile,
    stage: Stage,
    model: impl FnOnce() -> Result<&'model mut Listener, ModelError>,
) -> Result<Progress, Obstacle> {
    Ok(match stage {
        Stage::Print(mut print) => match print.step()? {
            None => Progress::Continue(Stage::Print(print)),
            Some(print) => {
                if library.save_sound(file.file, &print.sound).await? {
                    Progress::Heard
                } else {
                    let expected = print.seconds.or(file.seconds);
                    let hearing = Hearing::open(&file.path, expected, WINDOWS)?;
                    Progress::Continue(Stage::Hear(print.sound, Box::new(hearing)))
                }
            }
        },
        Stage::Hear(sound, mut hearing) => Progress::Continue(match hearing.step()? {
            None => Stage::Hear(sound, hearing),
            Some(listening) => Stage::Encode(sound, listening, Vec::new()),
        }),
        Stage::Encode(sound, listening, mut vectors) => {
            if let Some(window) = listening.windows.get(vectors.len()) {
                vectors.push(model()?.hear(window)?);
                Progress::Continue(Stage::Encode(sound, listening, vectors))
            } else {
                let analysis = TrackAnalysis {
                    seconds: listening.seconds,
                    volume: listening.volume,
                    signal: listening.signal,
                    vector: SoundVector::from_windows(&vectors).ok_or(ModelError::Output)?,
                };
                library.save_track_analysis(&sound, &analysis).await?;
                Progress::Heard
            }
        }
    })
}

/// Stores the problem of a file. A file that is not there now can come back, so it stays without a
/// problem and waits for the next list.
async fn refuse(
    library: &Library,
    file: &UnheardFile,
    error: &SoundError,
) -> Result<(), AnalysisError> {
    match FileProblem::from(error) {
        FileProblem::Unreadable => Ok(()),
        problem => Ok(library.save_file_problem(file.file, problem).await?),
    }
}

#[cfg(test)]
mod tests {
    use readsonance_music::Tag;
    use readsonance_music::vocabulary::{Amount, Function};

    use super::*;

    fn file(id: i64, album: &str, function: Option<Function>) -> UnheardFile {
        let mut tags = Tags::default();
        if let Some(function) = function {
            tags.set(Tag::Function(function), 0.7);
        }
        UnheardFile {
            file: id,
            path: "one.mp3".into(),
            album: Some(album.to_owned()),
            seconds: None,
            tags,
            vocals: None,
        }
    }

    fn order(mut queue: Queue, scenes: &[Tags]) -> Vec<i64> {
        std::iter::from_fn(|| {
            let file = queue.next(scenes)?;
            *queue.albums.entry(file.album).or_default() += 1;
            Some(file.file)
        })
        .collect()
    }

    #[test]
    fn starts_with_what_the_next_scenes_need() {
        let mut song = file(1, "A", Some(Function::Combat));
        song.vocals = Some(Vocals::Lyrics);
        let files = vec![
            song,
            file(2, "A", None),
            file(3, "A", None),
            file(4, "B", None),
            file(5, "B", Some(Function::Combat)),
        ];
        let queue = || Queue {
            files: files.clone(),
            ..Queue::default()
        };
        let mut scene = Tags::default();
        scene
            .functions
            .insert(Function::Combat, Amount::clamped(1.0));
        assert_eq!(order(queue(), &[scene]), [5, 2, 3, 4, 1]);
        // Without a book, the albums take turns.
        assert_eq!(order(queue(), &[]), [2, 4, 3, 5, 1]);
    }
}
