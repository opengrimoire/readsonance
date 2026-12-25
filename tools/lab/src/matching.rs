//! Chooses music for the labeled scenes in several ways and judges the choices.
//!
//! The judge only sees the labels of the scene and the words of the artist of the track.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use readsonance_book::Locator;
use readsonance_director::{Weights, fit};
use readsonance_music::describe;
use readsonance_music::vocabulary::{Tags, VERSION};
use readsonance_scenes::{Passage, cue_sheet, summary};
use serde::{Deserialize, Serialize};

use crate::books::{BookEntry, Split, load};
use crate::embed;
use crate::files::{LabError, read_json, read_lines, write_lines};
use crate::labels::Label;
use crate::listen::Heard;
use crate::random::Random;
use crate::scenes::{impressions, middle, read_vectors, scene_at};
use crate::spans::Span;
use crate::tracks::{Track, TrackSplit};

const FULL: &str = "scenes";
const CHAPTERS: &str = "one mood per chapter";
const RANDOM: &str = "random";
/// Results of the gates, next to the definitions. A gate with a line here cannot be opened again.
const RESULTS: &str = "gate-results.jsonl";
pub const BOOKS: &str = "books.json";

/// The definitions in `gate.json`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    version: u32,
    #[serde(rename = "about")]
    _about: String,
    fits: Fits,
    clashes_with_any: Clashes,
    tracks_per_scene: usize,
    #[serde(rename = "about_tracks_per_scene")]
    _about_tracks: String,
    pass: Pass,
    bootstrap: Bootstrap,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fits {
    shared_functions: usize,
    mood_distance_at_most: f32,
    energy_distance_at_most: f32,
    tension_distance_at_most: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Clashes {
    mood_distance_at_least: f32,
    energy_distance_at_least: f32,
    tension_distance_at_least: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pass {
    fits_times_random_at_least: f64,
    clashes_times_random_at_most: f64,
    #[serde(rename = "better_than_chapter")]
    _better_than_chapter: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bootstrap {
    draws: usize,
    seed: u64,
    interval: f64,
}

/// Where the files of a run are.
pub struct Paths<'a> {
    /// `tools/lab/data`.
    pub data: &'a Path,
    /// Folder of the EPUB files.
    pub books: &'a Path,
    /// Output of `lab embed`. A gate writes it.
    pub passages: &'a Path,
    /// Output of `lab listen` for the tracks of the split.
    pub heard: &'a Path,
    /// Receives what each way chose for each scene.
    pub choices: &'a Path,
    /// Library of ONNX Runtime.
    pub runtime: &'a Path,
    /// Folder of the models.
    pub models: &'a Path,
}

/// The rates of one way to choose, per scene.
struct Choice {
    name: &'static str,
    /// Positions of the chosen tracks.
    chosen: Vec<Vec<usize>>,
    fits: Vec<f64>,
    clashes: Vec<f64>,
}

/// A rate and the interval that contains it in most samples of the scenes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rate {
    mean: f64,
    low: f64,
    high: f64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    choice: String,
    fits: Rate,
    clashes: Rate,
}

/// What one way chose for one scene.
#[derive(Debug, Serialize)]
struct Row {
    span: String,
    book: String,
    /// First passage of the chapter, and the one after its last.
    chapter: (usize, usize),
    choice: &'static str,
    tracks: Vec<String>,
    fits: f64,
    clashes: f64,
}

/// What a run found.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Outcome {
    split: Split,
    /// The code and the definitions that made it.
    commit: String,
    definitions: u32,
    vocabulary: u32,
    scenes: usize,
    tracks: usize,
    choices: Vec<Line>,
    fits_times_random: Rate,
    clashes_times_random: Rate,
    /// Fits less clashes, compared with one mood per chapter.
    above_chapter: Rate,
    passed: bool,
}

/// Judges every way to choose on one split. The books of a gate are opened only here, and once.
pub fn run(split: Split, paths: &Paths<'_>) -> Result<(), LabError> {
    let gate: Gate = read_json(&paths.data.join("gate.json"))?;
    let list = paths.data.join(BOOKS);
    let results = paths.data.join(RESULTS);
    let tracks_of = match split {
        Split::Training => return Err("the training books are never measured".into()),
        Split::Development => TrackSplit::Development,
        Split::TestA | Split::TestB => TrackSplit::Gate,
    };
    let is_gate = tracks_of == TrackSplit::Gate;
    let commit = if is_gate {
        let commit = committed()?;
        check_order(split, &read_results(&results)?)?;
        embed::run(
            &[split],
            &list,
            paths.books,
            &paths.data.join("spans.jsonl"),
            paths.runtime,
            paths.models,
            paths.passages,
        )?;
        commit
    } else {
        "not a gate".to_owned()
    };
    let (scenes, tracks) = (
        read_scenes(split, paths.data, paths.books, paths.passages)?,
        read_tracks(tracks_of, paths.data, paths.heard)?,
    );
    let (outcome, rows) = judge(split, commit, &gate, &scenes, &tracks)?;
    // The gate counts as opened before anything shows what it found.
    if is_gate {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&results)?;
        serde_json::to_writer(&mut file, &outcome)?;
        file.write_all(b"\n")?;
    }
    write_lines(paths.choices, &rows)?;
    print(&outcome);
    Ok(())
}

/// The commit of the code, only when nothing differs from it.
fn committed() -> Result<String, LabError> {
    let git = |arguments: &[&str]| -> Result<String, LabError> {
        let output = Command::new("git").args(arguments).output()?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    };
    if git(&["status", "--porcelain"])?.is_empty() {
        git(&["rev-parse", "HEAD"])
    } else {
        Err("commit the definitions and the method before a gate is opened".into())
    }
}

fn read_results(path: &Path) -> Result<Vec<Outcome>, LabError> {
    if path.exists() {
        read_lines(path)
    } else {
        Ok(Vec::new())
    }
}

/// A gate opens once, and the second one only after the first one failed.
fn check_order(split: Split, results: &[Outcome]) -> Result<(), LabError> {
    if results.iter().any(|outcome| outcome.split == split) {
        return Err("this gate was already opened".into());
    }
    let first_failed = results
        .iter()
        .any(|outcome| outcome.split == Split::TestA && !outcome.passed);
    if split == Split::TestB && !first_failed {
        return Err("the second gate opens only after the first one failed".into());
    }
    Ok(())
}

/// A labeled scene and what each method says about it.
pub struct SceneCase {
    /// ID of the labeled place.
    pub span: String,
    /// ID of the book.
    pub source: String,
    /// Where its scene starts and ends.
    pub range: ((u32, u32), (u32, u32)),
    /// First passage of the chapter, and the one after its last.
    passages: (usize, usize),
    /// What people or models that read it say.
    pub label: Tags,
    /// What the method says about the scene.
    pub scene: Tags,
    chapter: Tags,
    /// The mean of the whole book.
    pub book: Tags,
}

/// A track with an open license.
pub struct TrackCase {
    /// Its own ID.
    pub id: String,
    /// Tags from the words of the artist.
    pub reference: Tags,
    /// What the analysis says about its sound.
    pub heard: Tags,
    /// Length in seconds.
    pub seconds: f64,
}

/// Reads the labeled scenes of a split and describes them with the method.
pub fn read_scenes(
    split: Split,
    data: &Path,
    books: &Path,
    passages: &Path,
) -> Result<Vec<SceneCase>, LabError> {
    let spans: Vec<Span> = read_lines(&data.join("spans.jsonl"))?;
    let labels: BTreeMap<String, Tags> = read_lines::<Label>(&data.join("labels.jsonl"))?
        .into_iter()
        .map(|label| (label.id, label.tags))
        .collect();
    let vectors = read_vectors(passages)?;
    let mut cases = Vec::new();
    for entry in read_json::<Vec<BookEntry>>(&data.join(BOOKS))? {
        if entry.split != split {
            continue;
        }
        let vectors = vectors
            .get(&entry.id)
            .ok_or_else(|| format!("{} has no vectors", entry.id))?;
        let book = load(books, &entry)?;
        let (passages, impressions) = impressions(&book, &entry.id, vectors)?;
        let sheet = cue_sheet(&book, &passages, &impressions);
        let whole = summary(&passages, &impressions, 0..passages.len());
        let chapters: Vec<(u32, u32)> = book
            .chapters()
            .iter()
            .map(|chapter| (chapter.start.section, chapter.start.offset))
            .collect();
        let chapter_of = |place: (u32, u32)| chapters.partition_point(|start| *start <= place);
        let place = |place: Locator| (place.section, place.offset);
        for span in spans.iter().filter(|span| span.book == entry.id) {
            let Some(label) = labels.get(&span.id) else {
                continue;
            };
            let scene = scene_at(&sheet, span).ok_or("a span is outside every scene")?;
            let wanted = chapter_of(middle(span));
            let inside =
                |passage: &Passage| chapter_of((passage.section, passage.start)).cmp(&wanted);
            let first = passages.partition_point(|passage| inside(passage).is_lt());
            let last = passages.partition_point(|passage| inside(passage).is_le());
            cases.push(SceneCase {
                label: label.clone(),
                scene: scene.tags.clone(),
                chapter: summary(&passages, &impressions, first..last),
                passages: (first, last),
                span: span.id.clone(),
                source: entry.id.clone(),
                range: (place(scene.start), place(scene.end)),
                book: whole.clone(),
            });
        }
    }
    Ok(cases)
}

/// Reads the tracks of a split and describes them with the method.
pub fn read_tracks(
    split: TrackSplit,
    data: &Path,
    heard: &Path,
) -> Result<Vec<TrackCase>, LabError> {
    let heard: BTreeMap<String, Heard> = read_lines::<Heard>(heard)?
        .into_iter()
        .map(|heard| (heard.id.clone(), heard))
        .collect();
    read_lines::<Track>(&data.join("tracks.jsonl"))?
        .into_iter()
        .filter(|track| track.split == split)
        .map(|track| {
            let heard = heard
                .get(&track.id)
                .ok_or_else(|| format!("{} was not heard", track.id))?;
            Ok(TrackCase {
                id: track.id,
                heard: describe(&heard.windows, &heard.signal, None).tags,
                seconds: heard.seconds,
                reference: track.reference,
            })
        })
        .collect()
}

/// Steps in a distance. Labels have at most two decimals, and 32-bit numbers would otherwise put
/// 0.6 - 0.25 above 0.35.
const DISTANCE_STEPS: f32 = 1000.0;

/// How far apart two scales are. A missing one counts as an error of the data.
fn distance(one: Option<f32>, two: Option<f32>) -> Result<f32, LabError> {
    match (one, two) {
        (Some(one), Some(two)) => Ok(((one - two).abs() * DISTANCE_STEPS).round() / DISTANCE_STEPS),
        _ => Err("a label or a reference has no value for a scale".into()),
    }
}

/// Whether a track fits a scene, and whether it clashes with it, by the definitions.
pub fn verdict(gate: &Gate, label: &Tags, reference: &Tags) -> Result<(bool, bool), LabError> {
    let mood = distance(label.mood.map(f32::from), reference.mood.map(f32::from))?;
    let energy = distance(label.energy.map(f32::from), reference.energy.map(f32::from))?;
    let tension = distance(
        label.tension.map(f32::from),
        reference.tension.map(f32::from),
    )?;
    let shared = label
        .functions
        .keys()
        .filter(|function| reference.functions.contains_key(function))
        .count();
    let fits = shared >= gate.fits.shared_functions
        && mood <= gate.fits.mood_distance_at_most
        && energy <= gate.fits.energy_distance_at_most
        && tension <= gate.fits.tension_distance_at_most;
    let clashes = mood >= gate.clashes_with_any.mood_distance_at_least
        || energy >= gate.clashes_with_any.energy_distance_at_least
        || tension >= gate.clashes_with_any.tension_distance_at_least;
    Ok((fits, clashes))
}

fn judge(
    split: Split,
    commit: String,
    gate: &Gate,
    scenes: &[SceneCase],
    tracks: &[TrackCase],
) -> Result<(Outcome, Vec<Row>), LabError> {
    let verdicts: Vec<Vec<(bool, bool)>> = scenes
        .iter()
        .map(|scene| {
            tracks
                .iter()
                .map(|track| verdict(gate, &scene.label, &track.reference))
                .collect()
        })
        .collect::<Result<_, LabError>>()?;
    let every = Choice::new(
        RANDOM,
        &verdicts,
        vec![(0..tracks.len()).collect(); scenes.len()],
    );
    let weights = Weights::default();
    let best = |name, scene_tags: fn(&SceneCase) -> &Tags, track_tags: fn(&TrackCase) -> &Tags| {
        let chosen: Vec<Vec<usize>> = scenes
            .iter()
            .map(|scene| {
                let mut order: Vec<(usize, f32)> = tracks
                    .iter()
                    .map(|track| fit(scene_tags(scene), track_tags(track), &weights).score)
                    .enumerate()
                    .collect();
                order.sort_by(|left, right| right.1.total_cmp(&left.1));
                order.truncate(gate.tracks_per_scene);
                order.into_iter().map(|(track, _)| track).collect()
            })
            .collect();
        Choice::new(name, &verdicts, chosen)
    };
    let choices = [
        every,
        best("one mood per book", |s| &s.book, |t| &t.heard),
        best(CHAPTERS, |s| &s.chapter, |t| &t.heard),
        best(FULL, |s| &s.scene, |t| &t.heard),
        best(
            "scenes, music tags of the artists",
            |s| &s.scene,
            |t| &t.reference,
        ),
        best(
            "labels of the scenes, music tags heard",
            |s| &s.label,
            |t| &t.heard,
        ),
        best(
            "labels and tags of the artists",
            |s| &s.label,
            |t| &t.reference,
        ),
    ];
    let named = |name: &str| {
        choices
            .iter()
            .find(|choice| choice.name == name)
            .ok_or("a choice is missing")
    };
    let (random, chapters, full) = (named(RANDOM)?, named(CHAPTERS)?, named(FULL)?);
    let samples = samples(&gate.bootstrap, scenes.len());
    let rate = |measure: &dyn Fn(&[usize]) -> f64| interval(&gate.bootstrap, &samples, measure);
    let ratio = |one: &[f64], two: &[f64], rows: &[usize]| mean(one, rows) / mean(two, rows);
    let gain =
        |choice: &Choice, rows: &[usize]| mean(&choice.fits, rows) - mean(&choice.clashes, rows);
    let fits_times_random = rate(&|rows| ratio(&full.fits, &random.fits, rows));
    let clashes_times_random = rate(&|rows| ratio(&full.clashes, &random.clashes, rows));
    let above_chapter = rate(&|rows| gain(full, rows) - gain(chapters, rows));
    let rows = rows(scenes, tracks, &choices);
    let outcome = Outcome {
        split,
        commit,
        definitions: gate.version,
        vocabulary: VERSION,
        scenes: scenes.len(),
        tracks: tracks.len(),
        passed: fits_times_random.mean >= gate.pass.fits_times_random_at_least
            && clashes_times_random.mean <= gate.pass.clashes_times_random_at_most
            && above_chapter.mean > 0.0,
        choices: choices
            .iter()
            .map(|choice| Line {
                choice: choice.name.to_owned(),
                fits: rate(&|rows| mean(&choice.fits, rows)),
                clashes: rate(&|rows| mean(&choice.clashes, rows)),
            })
            .collect(),
        fits_times_random,
        clashes_times_random,
        above_chapter,
    };
    Ok((outcome, rows))
}

/// The choices scene by scene. The random choice takes every track, so its list is left empty.
fn rows(scenes: &[SceneCase], tracks: &[TrackCase], choices: &[Choice]) -> Vec<Row> {
    let mut rows = Vec::new();
    for choice in choices {
        for (index, scene) in scenes.iter().enumerate() {
            let chosen = if choice.name == RANDOM {
                Vec::new()
            } else {
                choice.chosen[index]
                    .iter()
                    .map(|track| tracks[*track].id.clone())
                    .collect()
            };
            rows.push(Row {
                span: scene.span.clone(),
                book: scene.source.clone(),
                chapter: scene.passages,
                choice: choice.name,
                tracks: chosen,
                fits: choice.fits[index],
                clashes: choice.clashes[index],
            });
        }
    }
    rows
}

impl Choice {
    /// Rates of the chosen tracks of each scene.
    fn new(name: &'static str, verdicts: &[Vec<(bool, bool)>], chosen: Vec<Vec<usize>>) -> Self {
        let share = |read: fn(&(bool, bool)) -> bool| {
            verdicts
                .iter()
                .zip(&chosen)
                .map(|(row, tracks)| {
                    let count = tracks.iter().filter(|track| read(&row[**track])).count();
                    count as f64 / tracks.len().max(1) as f64
                })
                .collect()
        };
        Self {
            name,
            fits: share(|verdict| verdict.0),
            clashes: share(|verdict| verdict.1),
            chosen,
        }
    }
}

fn mean(values: &[f64], rows: &[usize]) -> f64 {
    rows.iter().map(|row| values[*row]).sum::<f64>() / rows.len().max(1) as f64
}

/// Many draws of the scenes with repeats, to know how much the numbers depend on these scenes.
fn samples(bootstrap: &Bootstrap, scenes: usize) -> Vec<Vec<usize>> {
    let mut random = Random::new(bootstrap.seed, "scenes");
    (0..bootstrap.draws)
        .map(|_| (0..scenes).map(|_| random.below(scenes)).collect())
        .collect()
}

fn interval(
    bootstrap: &Bootstrap,
    samples: &[Vec<usize>],
    measure: &dyn Fn(&[usize]) -> f64,
) -> Rate {
    let mut found: Vec<f64> = samples.iter().map(|rows| measure(rows)).collect();
    found.sort_by(f64::total_cmp);
    let outside = (1.0 - bootstrap.interval) / 2.0;
    let last = found.len().saturating_sub(1);
    let at = |share: f64| {
        let index = (share * last as f64).round() as usize;
        found.get(index).copied().unwrap_or(f64::NAN)
    };
    let every: Vec<usize> = (0..samples.first().map_or(0, Vec::len)).collect();
    Rate {
        mean: measure(&every),
        low: at(outside),
        high: at(1.0 - outside),
    }
}

fn print(outcome: &Outcome) {
    let show = |rate: &Rate| format!("{:.2} ({:.2} to {:.2})", rate.mean, rate.low, rate.high);
    println!("{} scenes, {} tracks", outcome.scenes, outcome.tracks);
    for line in &outcome.choices {
        println!(
            "{:40} fits {}, clashes {}",
            line.choice,
            show(&line.fits),
            show(&line.clashes)
        );
    }
    println!("fits, times random: {}", show(&outcome.fits_times_random));
    println!(
        "clashes, times random: {}",
        show(&outcome.clashes_times_random)
    );
    println!(
        "above one mood per chapter: {}",
        show(&outcome.above_chapter)
    );
    println!("{}", if outcome.passed { "PASSED" } else { "FAILED" });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> Gate {
        serde_json::from_str(include_str!("../data/gate.json")).unwrap()
    }

    fn tags(text: &str) -> Tags {
        serde_json::from_str(text).unwrap()
    }

    fn outcome(split: Split, passed: bool) -> Outcome {
        let rate = Rate {
            mean: 0.0,
            low: 0.0,
            high: 0.0,
        };
        Outcome {
            split,
            commit: String::new(),
            definitions: 1,
            vocabulary: VERSION,
            scenes: 0,
            tracks: 0,
            choices: Vec::new(),
            fits_times_random: rate,
            clashes_times_random: rate,
            above_chapter: rate,
            passed,
        }
    }

    #[test]
    fn a_track_can_fit_clash_or_neither() {
        let scene = tags(r#"{"mood":-0.5,"energy":0.8,"tension":0.8,"functions":{"combat":1}}"#);
        let same = tags(r#"{"mood":-0.2,"energy":0.7,"tension":0.7,"functions":{"combat":0.5}}"#);
        let other = tags(r#"{"mood":-0.2,"energy":0.7,"tension":0.7,"functions":{"grief":0.5}}"#);
        let calm = tags(r#"{"mood":-0.2,"energy":0.1,"tension":0.7,"functions":{"combat":1}}"#);
        let judge = |track| verdict(&gate(), &scene, track).unwrap();
        assert_eq!(judge(&same), (true, false));
        assert_eq!(judge(&other), (false, false));
        assert_eq!(judge(&calm), (false, true));
        let edge = tags(r#"{"mood":0,"energy":0.45,"tension":0.45,"functions":{"combat":1}}"#);
        assert_eq!(judge(&edge), (true, false));
        assert!(verdict(&gate(), &scene, &Tags::default()).is_err());
    }

    #[test]
    fn a_gate_opens_once_and_in_order() {
        assert!(check_order(Split::TestA, &[]).is_ok());
        assert!(check_order(Split::TestB, &[]).is_err());
        assert!(check_order(Split::TestA, &[outcome(Split::TestA, false)]).is_err());
        assert!(check_order(Split::TestB, &[outcome(Split::TestA, true)]).is_err());
        assert!(check_order(Split::TestB, &[outcome(Split::TestA, false)]).is_ok());
    }
}
