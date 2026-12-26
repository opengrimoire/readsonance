//! What a person says about the tags of a scene.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::vocabulary::{Amount, Color, Function, Mood, Setting, Tags};

/// A new value for one part of some tags. Nothing gives the part back to the app, and an empty set
/// says that none of its tags fits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "kebab-case")]
pub enum TagCorrection {
    /// From dark to bright.
    Mood(Option<Mood>),
    /// From still to full of action.
    Energy(Option<Amount>),
    /// From safe to threatening.
    Tension(Option<Amount>),
    /// Everything that happens.
    Functions(Option<BTreeSet<Function>>),
    /// All the places.
    Settings(Option<BTreeSet<Setting>>),
    /// All the periods and cultures.
    Colors(Option<BTreeSet<Color>>),
}

/// The part of the tags that a correction is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagPart {
    /// [`Tags::mood`].
    Mood,
    /// [`Tags::energy`].
    Energy,
    /// [`Tags::tension`].
    Tension,
    /// [`Tags::functions`].
    Functions,
    /// [`Tags::settings`].
    Settings,
    /// [`Tags::colors`].
    Colors,
}

impl TagPart {
    /// The stable name in stored records.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mood => "mood",
            Self::Energy => "energy",
            Self::Tension => "tension",
            Self::Functions => "functions",
            Self::Settings => "settings",
            Self::Colors => "colors",
        }
    }
}

impl TagCorrection {
    /// What it is about.
    pub fn part(&self) -> TagPart {
        match self {
            Self::Mood(_) => TagPart::Mood,
            Self::Energy(_) => TagPart::Energy,
            Self::Tension(_) => TagPart::Tension,
            Self::Functions(_) => TagPart::Functions,
            Self::Settings(_) => TagPart::Settings,
            Self::Colors(_) => TagPart::Colors,
        }
    }

    /// Whether it has a value, also an empty set.
    pub fn has_value(&self) -> bool {
        match self {
            Self::Mood(value) => value.is_some(),
            Self::Energy(value) | Self::Tension(value) => value.is_some(),
            Self::Functions(value) => value.is_some(),
            Self::Settings(value) => value.is_some(),
            Self::Colors(value) => value.is_some(),
        }
    }

    /// Gives the same part back to the app.
    #[must_use]
    pub fn without_value(&self) -> Self {
        match self {
            Self::Mood(_) => Self::Mood(None),
            Self::Energy(_) => Self::Energy(None),
            Self::Tension(_) => Self::Tension(None),
            Self::Functions(_) => Self::Functions(None),
            Self::Settings(_) => Self::Settings(None),
            Self::Colors(_) => Self::Colors(None),
        }
    }

    /// Puts the value into some tags. Without a value they stay as they are.
    pub fn apply(&self, tags: &mut Tags) {
        match self {
            Self::Mood(value) => tags.mood = value.or(tags.mood),
            Self::Energy(value) => tags.energy = value.or(tags.energy),
            Self::Tension(value) => tags.tension = value.or(tags.tension),
            Self::Functions(value) => replace(&mut tags.functions, value.as_ref()),
            Self::Settings(value) => replace(&mut tags.settings, value.as_ref()),
            Self::Colors(value) => replace(&mut tags.colors, value.as_ref()),
        }
    }
}

/// Every tag that a person chose applies in full.
fn replace<Tag: Copy + Ord>(tags: &mut BTreeMap<Tag, Amount>, chosen: Option<&BTreeSet<Tag>>) {
    if let Some(chosen) = chosen {
        *tags = chosen
            .iter()
            .map(|tag| (*tag, Amount::clamped(Amount::MAX)))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_replaces_one_part_and_nothing_changes_nothing() {
        let before = Tags {
            mood: Some(Mood::clamped(0.5)),
            functions: [(Function::Rest, Amount::clamped(0.4))].into(),
            ..Tags::default()
        };
        let mut tags = before.clone();
        TagCorrection::Mood(None).apply(&mut tags);
        TagCorrection::Functions(None).apply(&mut tags);
        assert_eq!(tags, before);

        TagCorrection::Functions(Some([Function::Combat].into())).apply(&mut tags);
        assert_eq!(
            tags.functions,
            [(Function::Combat, Amount::clamped(1.0))].into()
        );
        assert_eq!(tags.mood, before.mood);
        TagCorrection::Functions(Some(BTreeSet::new())).apply(&mut tags);
        assert!(tags.functions.is_empty());
    }

    #[test]
    fn none_on_purpose_is_not_the_choice_of_the_app() {
        let none = TagCorrection::Settings(Some(BTreeSet::new()));
        assert!(none.has_value());
        assert!(!none.without_value().has_value());
        assert_eq!(none.without_value().part(), none.part());
        let written = serde_json::to_string(&none).unwrap();
        assert_eq!(written, r#"{"field":"settings","value":[]}"#);
        assert_eq!(
            serde_json::from_str::<TagCorrection>(&written).unwrap(),
            none
        );
    }

    #[test]
    fn the_name_of_a_part_is_the_name_in_messages() {
        let all = [
            TagCorrection::Mood(None),
            TagCorrection::Energy(None),
            TagCorrection::Tension(None),
            TagCorrection::Functions(None),
            TagCorrection::Settings(None),
            TagCorrection::Colors(None),
        ];
        for correction in all {
            let written = serde_json::to_value(&correction).unwrap();
            assert_eq!(written["field"], correction.part().name());
        }
    }
}
