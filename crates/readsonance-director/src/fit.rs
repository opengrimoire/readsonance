use std::collections::BTreeMap;

use readsonance_music::vocabulary::{Amount, Color, Function, Mood, Setting, Tags};
use serde::{Deserialize, Serialize};

/// How much each part of the tags counts. A part that the scene or the track does not have does not
/// count.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    /// From dark to bright.
    pub mood: f32,
    /// From still to full of action.
    pub energy: f32,
    /// From safe to threatening.
    pub tension: f32,
    /// What happens.
    pub functions: f32,
    /// Where it happens.
    pub settings: f32,
    /// Period or culture.
    pub colors: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            mood: 0.5,
            energy: 0.5,
            tension: 0.5,
            functions: 0.5,
            settings: 0.2,
            colors: 0.3,
        }
    }
}

/// Where a scene is between two opposites, such as still and full of action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// In the first third.
    Low,
    /// In the middle.
    Middle,
    /// In the last third.
    High,
}

impl Level {
    /// `value` goes from 0 to 1.
    fn of(value: f32) -> Self {
        if value < 1.0 / 3.0 {
            Self::Low
        } else if value > 2.0 / 3.0 {
            Self::High
        } else {
            Self::Middle
        }
    }
}

/// One thing that a scene and a track share or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "tag")]
pub enum Aspect {
    /// From dark to bright.
    Mood(Level),
    /// From still to full of action.
    Energy(Level),
    /// From safe to threatening.
    Tension(Level),
    /// What happens in the scene.
    Function(Function),
    /// Where the scene happens.
    Setting(Setting),
    /// Period or culture of the book.
    Color(Color),
}

/// How well a track fits a scene, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// From -1 (the opposite) to 1 (the same). 0 when nothing can be compared.
    pub score: f32,
    /// The weight of the parts that both have. A score from few parts says little.
    pub compared: f32,
    /// What agrees, the most important first.
    pub reasons: Vec<Aspect>,
}

/// An agreement from -1 to 1 of one part, and how much it counts.
struct Part {
    aspect: Option<Aspect>,
    agreement: f32,
    weight: f32,
}

/// Compares the tags of a scene with the tags of a track.
pub fn fit(scene: &Tags, track: &Tags, weights: &Weights) -> Fit {
    let level = |aspect: fn(Level) -> Aspect, scene: Option<f32>, track: Option<f32>, weight| {
        let scene = scene?;
        Some(Part {
            aspect: Some(aspect(Level::of(scene))),
            agreement: 1.0 - 2.0 * (scene - track?).abs(),
            weight,
        })
    };
    let amount = |value: Option<Amount>| value.map(Amount::get);
    // The mood goes from -1 to 1, and the rest from 0 to 1.
    let share = |mood: Option<Mood>| mood.map(|mood| f32::midpoint(f32::from(mood), 1.0));
    let parts: Vec<Part> = [
        level(
            Aspect::Mood,
            share(scene.mood),
            share(track.mood),
            weights.mood,
        ),
        level(
            Aspect::Energy,
            amount(scene.energy),
            amount(track.energy),
            weights.energy,
        ),
        level(
            Aspect::Tension,
            amount(scene.tension),
            amount(track.tension),
            weights.tension,
        ),
        list(
            &scene.functions,
            &track.functions,
            weights.functions,
            Aspect::Function,
        ),
        list(
            &scene.settings,
            &track.settings,
            weights.settings,
            Aspect::Setting,
        ),
        list(&scene.colors, &track.colors, weights.colors, Aspect::Color),
    ]
    .into_iter()
    .flatten()
    .collect();
    let total: f32 = parts.iter().map(|part| part.weight).sum();
    if total <= 0.0 {
        return Fit {
            score: 0.0,
            compared: 0.0,
            reasons: Vec::new(),
        };
    }
    let sum: f32 = parts.iter().map(|part| part.agreement * part.weight).sum();
    Fit {
        score: sum / total,
        compared: total,
        reasons: reasons(parts),
    }
}

/// Compares two lists by the angle between them, so a list with many weak tags is not better.
fn list<T: Copy + Ord>(
    scene: &BTreeMap<T, Amount>,
    track: &BTreeMap<T, Amount>,
    weight: f32,
    aspect: fn(T) -> Aspect,
) -> Option<Part> {
    let length = |tags: &BTreeMap<T, Amount>| {
        tags.values()
            .map(|amount| amount.get().powi(2))
            .sum::<f32>()
            .sqrt()
    };
    let lengths = length(scene) * length(track);
    if lengths <= 0.0 {
        return None;
    }
    let shared: Vec<(T, f32)> = scene
        .iter()
        .filter_map(|(tag, amount)| Some((*tag, amount.get() * track.get(tag)?.get())))
        .collect();
    let product: f32 = shared.iter().map(|(_, product)| product).sum();
    let strongest = shared
        .iter()
        .filter(|(_, product)| *product > 0.0)
        .max_by(|left, right| left.1.total_cmp(&right.1));
    Some(Part {
        aspect: strongest.map(|(tag, _)| aspect(*tag)),
        agreement: (2.0 * product / lengths - 1.0).min(1.0),
        weight,
    })
}

/// The parts that agree, by how much they add to the score.
fn reasons(parts: Vec<Part>) -> Vec<Aspect> {
    let mut found: Vec<(f32, Aspect)> = parts
        .into_iter()
        .filter(|part| part.agreement > 0.0 && part.weight > 0.0)
        .filter_map(|part| Some((part.agreement * part.weight, part.aspect?)))
        .collect();
    found.sort_by(|left, right| right.0.total_cmp(&left.0));
    found.into_iter().map(|(_, aspect)| aspect).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(text: &str) -> Tags {
        serde_json::from_str(text).unwrap()
    }

    fn battle() -> Tags {
        tags(r#"{"mood":-0.5,"energy":0.9,"tension":0.9,"functions":{"combat":1,"danger":0.5}}"#)
    }

    fn score(scene: &Tags, track: &Tags) -> f32 {
        fit(scene, track, &Weights::default()).score
    }

    #[test]
    fn the_same_tags_fit_best_and_opposite_tags_clash() {
        let calm = tags(r#"{"mood":0.8,"energy":0.1,"tension":0,"functions":{"rest":1}}"#);
        assert!((score(&battle(), &battle()) - 1.0).abs() < 1e-5);
        assert!(score(&battle(), &calm) < -0.5);
        assert_eq!(score(&battle(), &calm), score(&calm, &battle()));
    }

    #[test]
    fn unknown_parts_do_not_count() {
        let only_mood = tags(r#"{"mood":-0.5}"#);
        assert_eq!(score(&battle(), &only_mood), 1.0);
        let nothing = fit(&battle(), &Tags::default(), &Weights::default());
        assert_eq!((nothing.score, nothing.reasons), (0.0, Vec::new()));
    }

    #[test]
    fn a_score_says_how_much_it_compared() {
        let compared = |track: &Tags| fit(&battle(), track, &Weights::default()).compared;
        assert_eq!(compared(&tags(r#"{"mood":-0.5}"#)), 0.5);
        assert_eq!(compared(&battle()), 2.0);
    }

    #[test]
    fn a_track_of_another_period_loses_against_the_same_track_without_one() {
        let mut scene = battle();
        scene.colors = tags(r#"{"colors":{"medieval":0.8}}"#).colors;
        let mut futuristic = battle();
        futuristic.colors = tags(r#"{"colors":{"futuristic":0.8}}"#).colors;
        assert!(score(&scene, &futuristic) < score(&scene, &battle()));
    }

    #[test]
    fn the_reasons_say_what_agrees_and_start_with_the_strongest() {
        let track = tags(r#"{"mood":0.9,"energy":0.6,"functions":{"combat":1,"triumph":0.3}}"#);
        let found = fit(&battle(), &track, &Weights::default());
        assert_eq!(
            found.reasons,
            [
                Aspect::Function(Function::Combat),
                Aspect::Energy(Level::High)
            ]
        );
    }
}
