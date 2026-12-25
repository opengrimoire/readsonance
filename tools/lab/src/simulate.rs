//! Reads the development books with the director, and shows what its least rank does.

use std::path::Path;
use std::time::Duration;

use readsonance_director::simulate::{Habit, Simulation, rank};
use readsonance_director::{Config, FileId, Source, Track};
use readsonance_music::catalog::{CatalogTrack, Link, read_catalog};
use readsonance_music::vocabulary::{Tags, Vocals};
use readsonance_music::{Guess, guess};
use readsonance_scenes::cue_sheet;

use crate::books::{BookEntry, Split, load};
use crate::files::{LabError, read_json};
use crate::matching::{BOOKS, Gate, SceneCase, read_scenes, read_tracks, verdict};
use crate::scenes::{impressions, read_vectors};
use crate::tracks::TrackSplit;

const HOURS: u64 = 4;
const SEED: u64 = 20_261_225;
const LEAST_RANKS: [f32; 9] = [0.0, 0.1, 0.2, 0.3, 0.35, 0.4, 0.45, 0.5, 0.6];

/// The tags that the director sees and the ones that the judge sees.
struct Pair {
    seen: Tags,
    truth: Tags,
}

/// Prints how the least rank changes the choices, and some hours of reading per book.
pub fn run(
    data: &Path,
    books: &Path,
    passages: &Path,
    heard: &Path,
    catalog: &Path,
) -> Result<(), LabError> {
    let gate: Gate = read_json(&data.join("gate.json"))?;
    let scenes = read_scenes(Split::Development, data, books, passages)?;
    let open = read_tracks(TrackSplit::Development, data, heard)?;
    let catalog = read_folder(catalog)?;
    let analyzed: Vec<Pair> = open
        .iter()
        .map(|track| Pair {
            seen: track.heard.clone(),
            truth: track.reference.clone(),
        })
        .collect();
    let described: Vec<Pair> = catalog
        .iter()
        .map(|track| track.known().tags)
        .filter(|tags| tags.mood.is_some() && tags.energy.is_some() && tags.tension.is_some())
        .map(|tags| Pair {
            seen: tags.clone(),
            truth: tags,
        })
        .collect();
    println!("{} analyzed tracks with an open license", analyzed.len());
    compare(&gate, &scenes, &analyzed)?;
    println!(
        "{} tracks of the catalog, if its tags are right",
        described.len()
    );
    compare(&gate, &scenes, &described)?;

    let named: Vec<Pair> = catalog
        .iter()
        .map(|track| Pair {
            seen: names_of(track).tags,
            truth: track.known().tags,
        })
        .filter(|pair| pair.seen != Tags::default())
        .collect();
    println!(
        "{} tracks of the catalog with a word in the title, before any analysis",
        named.len()
    );
    compare(&gate, &scenes, &named)?;

    let videos = catalog.iter().map(playable);
    let files = (0..).zip(&open).map(|(number, track)| Track {
        id: format!("open{number:08}")
            .try_into()
            .unwrap_or_else(|error| unreachable!("{}: {error}", track.id)),
        sources: [Source::File(FileId(number))].into(),
        tags: track.heard.clone(),
        vocals: Some(Vocals::None),
        style: None,
        soundtrack: None,
        is_loop: false,
        length: Some(Duration::from_secs_f64(track.seconds)),
        peak: None,
    });
    let only_catalog: Vec<Track> = videos.collect();
    let mixed: Vec<Track> = only_catalog.iter().cloned().chain(files).collect();
    let vectors = read_vectors(passages)?;
    for entry in read_json::<Vec<BookEntry>>(&data.join(BOOKS))? {
        if entry.split != Split::Development {
            continue;
        }
        let vectors = vectors
            .get(&entry.id)
            .ok_or_else(|| format!("{} has no vectors", entry.id))?;
        let book = load(books, &entry)?;
        let (passages, impressions) = impressions(&book, &entry.id, vectors)?;
        let simulation = Simulation {
            config: Config::default(),
            sections: book
                .sections
                .iter()
                .map(|section| section.length())
                .collect(),
            sheet: cue_sheet(&book, &passages, &impressions),
            tracks: only_catalog.clone(),
            seed: SEED,
        };
        println!("{}", entry.id);
        for habit in Habit::ALL {
            let report = simulation.run(habit, Duration::from_hours(HOURS));
            println!("  catalog, {habit:?}: {report}");
        }
        let both = Simulation {
            tracks: mixed.clone(),
            ..simulation
        };
        let report = both.run(Habit::Steady, Duration::from_hours(HOURS));
        println!("  catalog and files, Steady: {report}");
        let only_names = Simulation {
            tracks: catalog.iter().map(playable_by_name).collect(),
            ..both
        };
        let report = only_names.run(Habit::Steady, Duration::from_hours(HOURS));
        println!("  only the words of the titles, Steady: {report}");
    }
    Ok(())
}

fn read_folder(folder: &Path) -> Result<Vec<CatalogTrack>, LabError> {
    let mut found = Vec::new();
    for file in std::fs::read_dir(folder)? {
        let path = file?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "jsonl")
        {
            found.extend(read_catalog(&std::fs::read_to_string(path)?)?);
        }
    }
    found.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(found)
}

fn playable(track: &CatalogTrack) -> Track {
    let known = track.known();
    Track {
        id: track.id.clone(),
        sources: track
            .links
            .iter()
            .map(|Link::Youtube(video)| Source::Youtube(video.clone()))
            .collect(),
        tags: known.tags,
        vocals: known.vocals,
        style: None,
        soundtrack: track.work.clone(),
        is_loop: false,
        length: None,
        peak: None,
    }
}

/// What the app guesses about a track before it hears it, when its album is a soundtrack.
fn names_of(track: &CatalogTrack) -> Guess {
    let album = track.work.as_ref().map(|work| format!("{work} Soundtrack"));
    guess(track.title.as_str(), album.as_deref())
}

fn playable_by_name(track: &CatalogTrack) -> Track {
    let words = names_of(track);
    Track {
        tags: words.tags,
        vocals: words.vocals,
        ..playable(track)
    }
}

/// For each least rank: how many scenes get music, and how good the equally good tracks are.
fn compare(gate: &Gate, scenes: &[SceneCase], tracks: &[Pair]) -> Result<(), LabError> {
    let config = Config::default();
    println!("  least rank | scenes with music | fits | clashes | tracks per scene");
    for least in LEAST_RANKS {
        let (mut served, mut fits, mut clashes, mut choices) = (0_usize, 0.0, 0.0, 0_usize);
        for scene in scenes {
            let mut ranks = Vec::new();
            for track in tracks {
                let rank = rank(&scene.scene, &track.seen, &config);
                if rank >= least {
                    ranks.push((rank, verdict(gate, &scene.label, &track.truth)?));
                }
            }
            let best = ranks.iter().map(|(rank, _)| *rank).fold(f32::MIN, f32::max);
            let near: Vec<(bool, bool)> = ranks
                .iter()
                .filter(|(rank, _)| *rank >= best - config.near_best)
                .map(|(_, verdict)| *verdict)
                .collect();
            choices += ranks.len();
            if near.is_empty() {
                continue;
            }
            let share = |read: fn(&(bool, bool)) -> bool| {
                near.iter().filter(|verdict| read(verdict)).count() as f64 / near.len() as f64
            };
            served += 1;
            fits += share(|verdict| verdict.0);
            clashes += share(|verdict| verdict.1);
        }
        let count = served.max(1) as f64;
        println!(
            "  {least:10.2} | {served:9} of {:4} | {:.2} | {:7.2} | {:.1}",
            scenes.len(),
            fits / count,
            clashes / count,
            choices as f64 / scenes.len().max(1) as f64,
        );
    }
    Ok(())
}
