//! Joins passages into scenes.
//!
//! A scene is a run of passages with similar tags. The split with the lowest total cost wins. A
//! scene costs the differences inside it, in words, plus a fixed price, which is lower after a break
//! that the book shows. A short scene costs more.

use std::ops::Range;

use crate::Passage;

/// Price of a scene. One word whose tags are one deviation away from its scene costs 1.
const SCENE_PRICE: f64 = 420.0;
/// Part of the price that remains after a title, a break or a new section.
const PRICE_AFTER_BREAK: f64 = 0.35;
/// A scene with fewer words, about one minute of reading, pays more.
const SHORT_SCENE_WORDS: f64 = 300.0;
/// How many times the price of a scene is added to one without words.
const SHORT_SCENE_PRICE: f64 = 1.5;
/// The most passages in one scene. It keeps the time linear in the length of the book.
const MOST_PASSAGES: usize = 60;

/// Splits a book into scenes: ranges of passages, in order and without gaps.
///
/// `features` has one row per passage, with the same number of columns in all of them.
pub(crate) fn split(passages: &[Passage], features: &[Vec<f64>]) -> Vec<Range<usize>> {
    let sums = Sums::new(passages, features);
    // For each number of passages: the lowest cost, and where its last scene starts.
    let mut best = vec![(0.0, 0)];
    for end in 1..=passages.len() {
        let first = end.saturating_sub(MOST_PASSAGES);
        let choice = (first..end)
            .map(|start| (best[start].0 + sums.cost(start..end, passages), start))
            .min_by(|left, right| left.0.total_cmp(&right.0));
        best.extend(choice);
    }
    let mut scenes = Vec::new();
    let mut end = passages.len();
    while end > 0 {
        let start = best[end].1;
        scenes.push(start..end);
        end = start;
    }
    scenes.reverse();
    scenes
}

/// Running totals, so the cost of any range takes the same time.
struct Sums {
    words: Vec<f64>,
    values: Vec<Vec<f64>>,
    squares: Vec<f64>,
}

impl Sums {
    fn new(passages: &[Passage], features: &[Vec<f64>]) -> Self {
        let width = features.first().map_or(0, Vec::len);
        let mut sums = Self {
            words: vec![0.0],
            values: vec![vec![0.0; width]],
            squares: vec![0.0],
        };
        for (index, (passage, row)) in passages.iter().zip(features).enumerate() {
            let words = passage.words as f64;
            let values = sums.values[index]
                .iter()
                .zip(row)
                .map(|(sum, value)| sum + value * words)
                .collect();
            let square: f64 = row.iter().map(|value| value * value).sum();
            sums.words.push(sums.words[index] + words);
            sums.values.push(values);
            sums.squares.push(sums.squares[index] + square * words);
        }
        sums
    }

    fn cost(&self, range: Range<usize>, passages: &[Passage]) -> f64 {
        let (start, end) = (range.start, range.end);
        let words = (self.words[end] - self.words[start]).max(1.0);
        let mean_square: f64 = self.values[end]
            .iter()
            .zip(&self.values[start])
            .map(|(to, from)| (to - from).powi(2))
            .sum();
        let differences = self.squares[end] - self.squares[start] - mean_square / words;
        let price = if passages[start].follows_break {
            SCENE_PRICE * PRICE_AFTER_BREAK
        } else {
            SCENE_PRICE
        };
        let missing = (1.0 - words / SHORT_SCENE_WORDS).max(0.0);
        differences + price + SCENE_PRICE * SHORT_SCENE_PRICE * missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passages(count: usize, breaks: &[usize]) -> Vec<Passage> {
        (0..count)
            .map(|index| Passage {
                section: 0,
                start: index as u32 * 500,
                end: index as u32 * 500 + 500,
                words: 100,
                follows_break: breaks.contains(&index),
                text: String::new(),
            })
            .collect()
    }

    /// Where the scenes start when each passage has one value.
    fn starts(values: &[f64], breaks: &[usize]) -> Vec<usize> {
        let rows: Vec<Vec<f64>> = values.iter().map(|value| vec![*value]).collect();
        let scenes = split(&passages(values.len(), breaks), &rows);
        let mut end = 0;
        for scene in &scenes {
            assert_eq!(scene.start, end);
            end = scene.end;
        }
        assert_eq!(end, values.len());
        scenes.into_iter().map(|scene| scene.start).collect()
    }

    #[test]
    fn a_lasting_change_starts_a_scene() {
        let mut values = vec![-1.0; 10];
        values.extend([1.0; 10]);
        assert_eq!(starts(&values, &[0]), [0, 10]);
    }

    #[test]
    fn one_calm_passage_inside_a_battle_is_not_a_scene() {
        let mut values = vec![1.0; 20];
        values[9] = -0.5;
        assert_eq!(starts(&values, &[0]), [0]);
    }

    #[test]
    fn a_scene_prefers_to_start_at_a_break() {
        let mut values = vec![-0.6; 9];
        values.extend([0.0, 0.0]);
        values.extend([0.6; 9]);
        assert_eq!(starts(&values, &[0, 11]), [0, 11]);
    }

    #[test]
    fn a_break_without_a_change_does_not_split() {
        assert_eq!(starts(&[0.0; 20], &[0, 10]), [0]);
        assert!(starts(&[], &[]).is_empty());
    }
}
