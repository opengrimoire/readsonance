//! Measures the analysis and the matching. Never shipped.

mod books;
mod files;
mod labels;
mod random;
mod spans;
mod tracks;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
usage: lab COMMAND

  outline BOOKS_JSON BOOKS_DIR
      Prints the size and the first chapters of each book.
  spans BOOKS_JSON BOOKS_DIR SPANS_JSONL TEXTS_DIR
      Chooses the places to label, and writes their text for the people or models that label them.
  tracks SOURCES_JSONL RULES_JSON TRACKS_JSONL
      Translates the words of the artists into tags and chooses the tracks.
  labels SPANS_JSONL FIRST_JSONL SECOND_JSONL LABELS_JSONL
      Joins two independent labels per scene and prints their agreement.";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["outline", list, folder] => books::outline(Path::new(list), Path::new(folder)),
        ["spans", list, folder, output, texts] => spans::choose(
            Path::new(list),
            Path::new(folder),
            Path::new(output),
            Path::new(texts),
        ),
        ["tracks", sources, rules, output] => {
            tracks::choose(Path::new(sources), Path::new(rules), Path::new(output))
        }
        ["labels", spans, first, second, output] => labels::merge(
            Path::new(spans),
            Path::new(first),
            Path::new(second),
            Path::new(output),
        ),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
