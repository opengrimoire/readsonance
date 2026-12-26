use crate::vocabulary::{Amount, Color, Function, Mood, Setting, TagList, Tags};

/// One place in [`Tags`], for a result that has a number per tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tag {
    /// The scale from dark to bright.
    Mood,
    /// The scale from still to full of action.
    Energy,
    /// The scale from safe to threatening.
    Tension,
    /// What happens.
    Function(Function),
    /// Where it happens.
    Setting(Setting),
    /// Period or culture.
    Color(Color),
}

impl Tag {
    /// Reads a name such as `mood` or `functions.combat`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.split_once('.') {
            None => match name {
                "mood" => Some(Self::Mood),
                "energy" => Some(Self::Energy),
                "tension" => Some(Self::Tension),
                _ => None,
            },
            Some(("functions", name)) => Function::from_name(name).map(Self::Function),
            Some(("settings", name)) => Setting::from_name(name).map(Self::Setting),
            Some(("colors", name)) => Color::from_name(name).map(Self::Color),
            Some(_) => None,
        }
    }
}

impl Tags {
    /// Sets one tag. A number outside the range of the tag becomes the nearest valid one.
    pub fn set(&mut self, tag: Tag, value: f32) {
        match tag {
            Tag::Mood => self.mood = Some(Mood::clamped(value)),
            Tag::Energy => self.energy = Some(Amount::clamped(value)),
            Tag::Tension => self.tension = Some(Amount::clamped(value)),
            Tag::Function(function) => {
                self.functions.insert(function, Amount::clamped(value));
            }
            Tag::Setting(setting) => {
                self.settings.insert(setting, Amount::clamped(value));
            }
            Tag::Color(color) => {
                self.colors.insert(color, Amount::clamped(value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_to_the_right_place() {
        let mut tags = Tags::default();
        for (name, value) in [
            ("mood", -3.0),
            ("functions.chase", 0.5),
            ("settings.sea", 2.0),
            ("colors.nordic", 0.25),
        ] {
            tags.set(Tag::from_name(name).unwrap(), value);
        }
        let expected = r#"{"mood":-1,"functions":{"chase":0.5},"settings":{"sea":1},"colors":{"nordic":0.25}}"#;
        assert_eq!(tags, serde_json::from_str(expected).unwrap());
        assert_eq!(Tag::from_name("functions.sea"), None);
        assert_eq!(Tag::from_name("volume"), None);
    }
}
