use std::ops::Range;
use std::sync::OnceLock;

use readsonance_book::Book;
use readsonance_models::{Heads, ModelError, TextEncoder, TextKind};
use readsonance_music::Tag;
use readsonance_music::vocabulary::Tags;

use crate::split::split;
use crate::{CueSheet, Passage, Peak, Scene};

const HEADS: &str = include_str!("../data/scene-heads-v1.json");
const WEIGHTS: &[u8] = include_bytes!("../data/scene-heads-v1.bin");

/// The usual difference between scenes, in the training labels and with the spread of the heads.
const MOOD_DEVIATION: f64 = 0.75;
const ENERGY_DEVIATION: f64 = 0.32;
const TENSION_DEVIATION: f64 = 0.45;
const FUNCTION_DEVIATION: f64 = 0.35;
/// How much a function counts in the split, next to a scale.
const FUNCTION_SHARE: f64 = 0.4;
/// A function with less weight is left out.
const LEAST_FUNCTION: f32 = 0.1;
/// A place or a period with less weight is left out, because a wrong one is worse than none.
const LEAST_PLACE: f32 = 0.3;
/// How far above the mean of its scene a passage must be to be its peak. Energy and tension
/// together go from 0 to 2.
const PEAK_RISE: f64 = 0.25;

/// What one passage is like: one number per head, in the order of the heads.
#[derive(Clone, Debug, PartialEq)]
pub struct Impression(Vec<f32>);

impl Impression {
    /// The impression for a vector of the text model, which the caller may have kept.
    pub fn from_vector(vector: &[f32]) -> Self {
        Self(heads().apply(vector))
    }

    /// The impression in the form that [`Impression::from_bytes`] reads.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    /// Reads a stored impression of this version of the method. The result is `None` when the bytes
    /// are not one.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (values, rest) = bytes.as_chunks();
        let values: Vec<f32> = values.iter().copied().map(f32::from_le_bytes).collect();
        let is_valid = rest.is_empty()
            && values.len() == heads().names().len()
            && values.iter().all(|value| value.is_finite());
        is_valid.then_some(Self(values))
    }
}

/// The heads of this version.
fn heads() -> &'static Heads<Tag> {
    static LOADED: OnceLock<Heads<Tag>> = OnceLock::new();
    LOADED.get_or_init(|| {
        Heads::read(HEADS, WEIGHTS, Tag::from_name)
            .expect("the heads in the repository are checked by a test")
    })
}

/// Version of the method. A cue sheet of another version must be made again.
pub fn method() -> u32 {
    heads().version()
}

/// Reads one passage with the text model. This is the slow part of the analysis.
///
/// # Errors
///
/// The model fails.
pub fn impression(passage: &Passage, encoder: &mut TextEncoder) -> Result<Impression, ModelError> {
    let vector = encoder.encode(&passage.text, TextKind::Passage)?;
    Ok(Impression::from_vector(&vector))
}

/// Splits a book into scenes and tags them.
///
/// `impressions` has one entry per passage. Each scene gets the mean of its passages, so a short
/// calm part inside a battle does not change its tags. The period belongs to the whole book.
pub fn cue_sheet(book: &Book, passages: &[Passage], impressions: &[Impression]) -> CueSheet {
    let whole = mean(passages, impressions, 0..passages.len());
    let scenes = split(passages, &features(impressions))
        .into_iter()
        .filter_map(|range| scene(book, passages, impressions, range, &whole))
        .collect();
    CueSheet {
        method: method(),
        scenes,
    }
}

fn scene(
    book: &Book,
    passages: &[Passage],
    impressions: &[Impression],
    range: Range<usize>,
    whole: &[f64],
) -> Option<Scene> {
    let inside = &passages[range.clone()];
    let (first, last) = (inside.first()?, inside.last()?);
    let words: usize = inside.iter().map(|passage| passage.words).sum();
    let values = mean(passages, impressions, range.clone());
    Some(Scene {
        start: book.locator(first.section, first.start)?,
        end: book.locator(last.section, last.end)?,
        words: u32::try_from(words).ok()?,
        peak: peak(book, inside, &impressions[range], &values),
        tags: tags(&values, whole),
    })
}

/// One set of tags for a part of a book, such as a chapter or the whole book.
///
/// This is the simple alternative to scenes: one mood that does not follow the text. As in a scene,
/// the period comes from the whole book.
pub fn summary(passages: &[Passage], impressions: &[Impression], part: Range<usize>) -> Tags {
    let whole = mean(passages, impressions, 0..passages.len());
    tags(&mean(passages, impressions, part), &whole)
}

/// The mean of a range of passages, by words.
fn mean(passages: &[Passage], impressions: &[Impression], range: Range<usize>) -> Vec<f64> {
    let mut total = vec![0.0; heads().names().len()];
    let mut words = 0.0;
    for (passage, impression) in passages[range.clone()].iter().zip(&impressions[range]) {
        words += passage.words as f64;
        for (sum, value) in total.iter_mut().zip(&impression.0) {
            *sum += f64::from(*value) * passage.words as f64;
        }
    }
    total.iter().map(|sum| sum / words.max(1.0)).collect()
}

/// The scales and functions of each passage, in units of the usual difference between scenes.
fn features(impressions: &[Impression]) -> Vec<Vec<f64>> {
    let factors: Vec<(usize, f64)> = heads()
        .names()
        .enumerate()
        .filter_map(|(column, tag)| match tag {
            Tag::Mood => Some((column, 1.0 / MOOD_DEVIATION)),
            Tag::Energy => Some((column, 1.0 / ENERGY_DEVIATION)),
            Tag::Tension => Some((column, 1.0 / TENSION_DEVIATION)),
            Tag::Function(_) => Some((column, FUNCTION_SHARE / FUNCTION_DEVIATION)),
            Tag::Setting(_) | Tag::Color(_) => None,
        })
        .collect();
    impressions
        .iter()
        .map(|impression| {
            factors
                .iter()
                .map(|(column, factor)| f64::from(impression.0[*column]) * factor)
                .collect()
        })
        .collect()
}

fn tags(values: &[f64], whole: &[f64]) -> Tags {
    let mut tags = Tags::default();
    for ((tag, value), of_book) in heads().names().zip(values).zip(whole) {
        let (value, least) = match tag {
            Tag::Mood | Tag::Energy | Tag::Tension => (*value, None),
            Tag::Function(_) => (*value, Some(LEAST_FUNCTION)),
            Tag::Setting(_) => (*value, Some(LEAST_PLACE)),
            Tag::Color(_) => (*of_book, Some(LEAST_PLACE)),
        };
        let value = value as f32;
        if least.is_none_or(|least| value >= least) {
            tags.set(tag, value);
        }
    }
    tags
}

fn peak(
    book: &Book,
    passages: &[Passage],
    impressions: &[Impression],
    values: &[f64],
) -> Option<Peak> {
    let intensity = |value: &dyn Fn(usize) -> f64| -> f64 {
        heads()
            .names()
            .enumerate()
            .filter(|(_, tag)| matches!(tag, Tag::Energy | Tag::Tension))
            .map(|(column, _)| value(column))
            .sum()
    };
    let usual = intensity(&|column| values[column]);
    let (index, most) = impressions
        .iter()
        .map(|impression| intensity(&|column| f64::from(impression.0[column])))
        .enumerate()
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    if most < usual + PEAK_RISE {
        return None;
    }
    let before: usize = passages[..index].iter().map(|passage| passage.words).sum();
    Some(Peak {
        at: book.locator(passages[index].section, passages[index].start)?,
        words_before: u32::try_from(before).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use readsonance_music::vocabulary::{Color, Function, Setting};

    use super::*;
    use crate::fixture::book;
    use crate::passages;

    /// An impression where every tag is 0 except the given ones.
    fn feeling(values: &[(Tag, f32)]) -> Impression {
        let value = |tag| {
            values
                .iter()
                .find(|(name, _)| *name == tag)
                .map_or(0.0, |(_, value)| *value)
        };
        Impression(heads().names().map(value).collect())
    }

    fn calm() -> Impression {
        feeling(&[
            (Tag::Mood, 0.5),
            (Tag::Function(Function::Rest), 0.8),
            (Tag::Function(Function::Combat), 0.05),
            (Tag::Setting(Setting::Forest), 0.6),
            (Tag::Color(Color::Medieval), 0.9),
        ])
    }

    fn battle(tension: f32) -> Impression {
        feeling(&[
            (Tag::Mood, -0.5),
            (Tag::Energy, 0.9),
            (Tag::Tension, tension),
            (Tag::Function(Function::Combat), 0.9),
            (Tag::Setting(Setting::Forest), 0.2),
        ])
    }

    #[test]
    fn a_book_becomes_scenes_with_places_and_tags() {
        let paragraph = format!("<p>{}</p>", "word ".repeat(100));
        let book = book(&[&paragraph.repeat(8), &paragraph.repeat(8)]);
        let passages = passages(&book);
        let mut impressions = vec![calm(); 8];
        impressions.extend(vec![battle(0.5); 8]);
        impressions[13] = battle(1.0);
        let sheet = cue_sheet(&book, &passages, &impressions);

        assert_eq!(sheet.method, method());
        let [first, second] = sheet.scenes.as_slice() else {
            panic!("expected two scenes, found {}", sheet.scenes.len());
        };
        assert_eq!((first.start.section, first.end.section), (0, 0));
        assert_eq!((second.start.section, second.start.offset), (1, 0));
        assert_eq!((first.words, second.words), (800, 800));
        assert_eq!(first.tags.main_function(), Some(Function::Rest));
        assert_eq!(second.tags.main_function(), Some(Function::Combat));
        assert!(!first.tags.functions.contains_key(&Function::Combat));
        assert!(first.tags.settings.contains_key(&Setting::Forest));
        assert!(second.tags.settings.is_empty());
        assert_eq!(first.peak, None);
        assert_eq!(second.peak.unwrap().words_before, 500);
        for scene in &sheet.scenes {
            assert!(scene.tags.colors.contains_key(&Color::Medieval));
        }
    }

    #[test]
    fn only_a_complete_impression_is_read_again() {
        let bytes = calm().to_bytes();
        assert_eq!(Impression::from_bytes(&bytes), Some(calm()));
        assert_eq!(Impression::from_bytes(&bytes[4..]), None);
        assert_eq!(Impression::from_bytes(&bytes[1..]), None);
        let mut broken = bytes;
        broken[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(Impression::from_bytes(&broken), None);
    }

    #[test]
    fn a_book_without_text_has_no_scenes() {
        let sheet = cue_sheet(&book(&["<p></p>"]), &[], &[]);
        assert!(sheet.scenes.is_empty());
    }
}
