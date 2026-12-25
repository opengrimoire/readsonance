//! Two independent labels per scene become one, and only where both agree.

use std::collections::BTreeMap;
use std::path::Path;

use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting, TagList, Tags};
use serde::{Deserialize, Serialize};

use crate::files::{LabError, read_lines, write_lines};
use crate::spans::Span;

/// Labels that differ by more than this are left out.
const MAX_MOOD_DIFFERENCE: f32 = 0.5;
const MAX_AMOUNT_DIFFERENCE: f32 = 0.25;
/// Amount of a function that both chose, but not both as the main one.
const SHARED_FUNCTION: f32 = 0.75;

/// The answer of one labeler.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    id: String,
    mood: Mood,
    energy: Amount,
    tension: Amount,
    functions: Vec<Function>,
    settings: Vec<Setting>,
    colors: Vec<Color>,
}

/// The tags of a scene on which both labelers agree.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    /// ID of the span.
    pub id: String,
    /// What both labelers say.
    pub tags: Tags,
}

/// Joins two sets of answers and prints how often they agree.
pub fn merge(spans: &Path, first: &Path, second: &Path, output: &Path) -> Result<(), LabError> {
    let first = by_id(read_lines(first)?);
    let second = by_id(read_lines(second)?);
    let mut pairs = Vec::new();
    for span in read_lines::<Span>(spans)? {
        let (Some(one), Some(two)) = (first.get(&span.id), second.get(&span.id)) else {
            return Err(format!("{} has no label from both", span.id).into());
        };
        pairs.push((one, two));
    }
    print_agreement(&pairs);
    let labels: Vec<Label> = pairs.iter().map(|(one, two)| join(one, two)).collect();
    write_lines(output, &labels)
}

fn by_id(answers: Vec<Answer>) -> BTreeMap<String, Answer> {
    answers
        .into_iter()
        .map(|answer| (answer.id.clone(), answer))
        .collect()
}

fn join(one: &Answer, two: &Answer) -> Label {
    let middle = |a: f32, b: f32, max: f32| ((a - b).abs() <= max).then_some((a + b) / 2.0);
    let amount =
        |a: Amount, b: Amount| middle(a.get(), b.get(), MAX_AMOUNT_DIFFERENCE).map(Amount::clamped);
    let functions = shared(&one.functions, &two.functions)
        .map(|function| {
            let is_main = one.functions.first() == Some(&function)
                && two.functions.first() == Some(&function);
            let weight = if is_main {
                Amount::MAX
            } else {
                SHARED_FUNCTION
            };
            (function, Amount::clamped(weight))
        })
        .collect();
    let full = Amount::clamped(Amount::MAX);
    Label {
        id: one.id.clone(),
        tags: Tags {
            mood: middle(one.mood.get(), two.mood.get(), MAX_MOOD_DIFFERENCE).map(Mood::clamped),
            energy: amount(one.energy, two.energy),
            tension: amount(one.tension, two.tension),
            functions,
            settings: shared(&one.settings, &two.settings)
                .map(|tag| (tag, full))
                .collect(),
            colors: shared(&one.colors, &two.colors)
                .map(|tag| (tag, full))
                .collect(),
        },
    }
}

fn shared<T: TagList>(one: &[T], two: &[T]) -> impl Iterator<Item = T> {
    one.iter().copied().filter(|tag| two.contains(tag))
}

fn print_agreement(pairs: &[(&Answer, &Answer)]) {
    let count = pairs.len().max(1) as f64;
    let share = |test: &dyn Fn(&Answer, &Answer) -> bool| {
        pairs.iter().filter(|(one, two)| test(one, two)).count() as f64 / count
    };
    println!("scenes: {}", pairs.len());
    for (name, level, max) in [
        (
            "mood",
            (|a| a.mood.get()) as fn(&Answer) -> f32,
            MAX_MOOD_DIFFERENCE,
        ),
        ("energy", |a| a.energy.get(), MAX_AMOUNT_DIFFERENCE),
        ("tension", |a| a.tension.get(), MAX_AMOUNT_DIFFERENCE),
    ] {
        let values: Vec<(f64, f64)> = pairs
            .iter()
            .map(|(one, two)| (f64::from(level(one)), f64::from(level(two))))
            .collect();
        println!(
            "{name}: correlation {:.2}, close enough {:.0}%",
            correlation(&values),
            100.0 * share(&|one, two| (level(one) - level(two)).abs() <= max)
        );
    }
    let same_main = share(&|one, two| one.functions.first() == two.functions.first());
    let by_chance: f64 = Function::ALL
        .iter()
        .map(|function| {
            share(&|one, _| one.functions.first() == Some(function))
                * share(&|_, two| two.functions.first() == Some(function))
        })
        .sum();
    println!(
        "main function: same {:.0}%, kappa {:.2}",
        100.0 * same_main,
        (same_main - by_chance) / (1.0 - by_chance)
    );
    println!(
        "some function in common: {:.0}%",
        100.0 * share(&|one, two| shared(&one.functions, &two.functions).next().is_some())
    );
    println!(
        "settings: same list {:.0}%",
        100.0 * share(&|one, two| same_set(&one.settings, &two.settings))
    );
    println!(
        "colors: same list {:.0}%",
        100.0 * share(&|one, two| same_set(&one.colors, &two.colors))
    );
}

fn same_set<T: TagList>(one: &[T], two: &[T]) -> bool {
    one.len() == two.len() && one.iter().all(|tag| two.contains(tag))
}

/// Pearson correlation, or 0 when one side is constant.
pub fn correlation(values: &[(f64, f64)]) -> f64 {
    let count = values.len().max(1) as f64;
    let mean = |side: fn(&(f64, f64)) -> f64| values.iter().map(side).sum::<f64>() / count;
    let (left, right) = (mean(|v| v.0), mean(|v| v.1));
    let sum = |term: &dyn Fn(f64, f64) -> f64| {
        values
            .iter()
            .map(|(a, b)| term(a - left, b - right))
            .sum::<f64>()
    };
    let spread = (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt();
    if spread > 0.0 {
        sum(&|a, b| a * b) / spread
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(mood: f32, functions: &[Function]) -> Answer {
        Answer {
            id: "x".to_owned(),
            mood: Mood::clamped(mood),
            energy: Amount::clamped(0.5),
            tension: Amount::clamped(0.5),
            functions: functions.to_vec(),
            settings: vec![Setting::Sea],
            colors: Vec::new(),
        }
    }

    #[test]
    fn only_what_both_say_stays() {
        let one = answer(0.5, &[Function::Combat, Function::Danger]);
        let two = answer(
            -0.25,
            &[Function::Danger, Function::Combat, Function::Chase],
        );
        let label = join(&one, &two);
        assert_eq!(label.tags.mood, None);
        assert_eq!(label.tags.energy, Some(Amount::clamped(0.5)));
        assert_eq!(label.tags.functions.len(), 2);
        assert!(!label.tags.functions.contains_key(&Function::Chase));
        assert_eq!(label.tags.settings.len(), 1);
    }

    #[test]
    fn correlation_of_a_line_is_one() {
        assert!((correlation(&[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)]) - 1.0).abs() < 1e-9);
        assert_eq!(correlation(&[(1.0, 1.0), (1.0, 2.0)]), 0.0);
    }
}
