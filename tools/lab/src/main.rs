//! Measures the analysis and the matching. Never shipped.

mod books;
mod characters;
mod embed;
mod files;
mod labels;
mod listen;
mod matching;
mod pairs;
mod random;
mod scenes;
mod simulate;
mod spans;
mod tracks;

use std::path::Path;
use std::process::ExitCode;

use books::Split;
use files::LabError;

const USAGE: &str = "\
usage: lab COMMAND

  outline BOOKS_JSON BOOKS_DIR
      Prints the size and the first chapters of each book.
  characters BOOKS_DIR LISTS_DIR
      Compares the characters of books with the lists in a folder.
  leaders CUES_JSONL BOOKS_DIR
      Prints who leads the scenes of each book.
  spans BOOKS_JSON BOOKS_DIR COUNT SPANS_JSONL TEXTS_DIR
      Chooses the places to label, and writes their text for the people or models that label them.
  tracks SOURCES_JSONL RULES_JSON TRACKS_JSONL
      Translates the words of the artists into tags and chooses the tracks.
  embed BOOKS_JSON BOOKS_DIR SPANS_JSONL RUNTIME_LIBRARY MODELS_DIR PASSAGES_JSONL
      Turns the passages of development books, and those near a span of training books, into vectors.
  listen FILES_JSONL WINDOWS RUNTIME_LIBRARY MODELS_DIR HEARD_JSONL
      Measures music files and keeps the vectors of the audio model.
  describe HEARD_JSONL TAGS_JSONL
  volume FILES_JSONL
      Writes the tags that the app hears in the files of `listen`, to compare them with Python.
  training-tracks SOURCES_JSONL RULES_JSON TRACKS_JSONL TRAINING_JSONL
      Chooses more tracks that teach the light classifier. None of them is in the first list.
  scenes BOOKS_JSON BOOKS_DIR PASSAGES_JSONL SPANS_JSONL LABELS_JSONL CUES_JSONL
      Splits the books of the passages into scenes and compares their tags with the labels.
  match SPLIT DATA_DIR BOOKS_DIR PASSAGES_JSONL HEARD_JSONL CHOICES_JSONL RUNTIME_LIBRARY MODELS_DIR
      Chooses music for the labeled scenes and judges it. SPLIT is development, test_a or test_b.
      A test opens once, only with everything committed, and its result goes to DATA_DIR.
  pairs DATA_DIR BOOKS_DIR PASSAGES_JSONL HEARD_JSONL COUNT PAIRS_JSONL
      Chooses two tracks per scene, one for the scene and one for the whole book, to compare them.
  simulate DATA_DIR BOOKS_DIR PASSAGES_JSONL HEARD_JSONL CATALOG_DIR
      Reads the development books with the director for some hours.
  labels SPANS_JSONL FIRST_JSONL SECOND_JSONL LABELS_JSONL
      Joins two independent labels per scene and prints their agreement.";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[&str]) -> Result<(), LabError> {
    let Some((command, values)) = arguments.split_first() else {
        return Err(USAGE.into());
    };
    let paths: Vec<&Path> = values.iter().map(Path::new).collect();
    match (*command, paths.as_slice()) {
        ("characters", [books, lists]) => characters::run(books, lists),
        ("leaders", [cues, books]) => characters::leaders(cues, books),
        ("outline", [list, folder]) => books::outline(list, folder),
        ("spans", [list, folder, _, output, texts]) => {
            spans::choose(list, folder, values[2].parse()?, output, texts)
        }
        ("tracks", [sources, rules, output]) => tracks::choose(sources, rules, output),
        ("training-tracks", [sources, rules, tracks, output]) => {
            tracks::training(sources, rules, tracks, output)
        }
        ("labels", [spans, first, second, output]) => labels::merge(spans, first, second, output),
        ("embed", [list, folder, spans, runtime, models, output]) => embed::run(
            &[Split::Development, Split::Training],
            list,
            folder,
            spans,
            runtime,
            models,
            output,
        ),
        ("listen", [files, _, runtime, models, output]) => {
            listen::run(files, values[1].parse()?, runtime, models, output)
        }
        ("describe", [heard, output]) => listen::describe(heard, output),
        ("volume", [files]) => listen::print_volume(files),
        ("scenes", [list, folder, embedded, spans, labels, output]) => {
            scenes::run(list, folder, embedded, spans, labels, output)
        }
        ("pairs", [data, books, passages, heard, _, output]) => {
            pairs::run(data, books, passages, heard, values[4].parse()?, output)
        }
        ("simulate", [data, books, passages, heard, catalog]) => {
            simulate::run(data, books, passages, heard, catalog)
        }
        ("match", [_, data, books, passages, heard, choices, runtime, models]) => matching::run(
            serde_json::from_value(values[0].into())?,
            &matching::Paths {
                data,
                books,
                passages,
                heard,
                choices,
                runtime,
                models,
            },
        ),
        _ => Err(USAGE.into()),
    }
}
