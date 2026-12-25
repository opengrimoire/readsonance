//! Finds who leads a part of the book.

use super::{Character, Mention, Role};

/// The first names of a scene say more about who it is about.
const OPENING_MENTIONS: usize = 3;
const OPENING_WEIGHT: f32 = 2.0;
/// Below this sum, the scene says too little about anybody.
const LEAST_WEIGHT: f32 = 4.0;
/// A leader has a clear majority: more than this share of the weight of all the characters.
const LEAST_SHARE: f32 = 0.55;

/// The index of the character who leads the text from one place to another, if one stands out.
///
/// Many scenes have no leader: two persons talk, or the book tells about a place.
pub fn leader(characters: &[Character], start: (u32, u32), end: (u32, u32)) -> Option<usize> {
    let mut mentions: Vec<(&Mention, usize)> = characters
        .iter()
        .enumerate()
        .flat_map(|(index, character)| {
            let mentions = character.mentions_between(start, end);
            mentions.iter().map(move |mention| (mention, index))
        })
        .collect();
    mentions.sort_unstable();

    let mut weights = vec![0.0; characters.len()];
    for (order, (mention, index)) in mentions.iter().enumerate() {
        let place = if order < OPENING_MENTIONS {
            OPENING_WEIGHT
        } else {
            1.0
        };
        weights[*index] += weight(mention.role) * place;
    }
    let total: f32 = weights.iter().sum();
    let (index, most) = weights
        .into_iter()
        .enumerate()
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    (most >= LEAST_WEIGHT && most > total * LEAST_SHARE).then_some(index)
}

fn weight(role: Role) -> f32 {
    match role {
        Role::Named => 0.3,
        Role::Present => 1.0,
        Role::Speaks => 1.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::characters;
    use crate::fixture::book;

    /// Who leads the second section, after a first one that makes both persons known.
    fn leads(scene: &str) -> Option<String> {
        let known = "<p>Then Anselmo smiled. Then Rocco smiled.</p>".repeat(10);
        let characters = characters(&book(&[&known, scene]));
        let found = leader(&characters, (1, 0), (2, 0));
        found.map(|index| characters[index].name().to_owned())
    }

    #[test]
    fn a_scene_about_one_person_has_a_leader() {
        let scene = "<p>Then Anselmo woke. The bells rang, and Anselmo went out. He saw Rocco. \
                     Nobody else saw Anselmo.</p>";
        assert_eq!(leads(scene).as_deref(), Some("Anselmo"));
    }

    #[test]
    fn a_talk_between_two_has_no_leader() {
        let scene = "<p>“No,” said Anselmo.</p><p>“Yes,” said Rocco.</p>".repeat(5);
        assert_eq!(leads(&scene), None);
    }

    #[test]
    fn a_scene_that_names_almost_nobody_has_no_leader() {
        assert_eq!(leads("<p>The sea was calm.</p>"), None);
        assert_eq!(leads("<p>The sea was calm, and Rocco slept.</p>"), None);
    }

    #[test]
    fn whom_others_talk_about_does_not_lead() {
        let english = "<p>Then Rocco came. “Where is Anselmo? They say that Anselmo hid, and that \
                       Anselmo took it,” said Rocco. And Rocco left.</p>";
        assert_eq!(leads(english).as_deref(), Some("Rocco"));
        let spanish = "<p>Luego vino Rocco.</p><p>—¿Y Anselmo? Dicen que Anselmo huyó con todo. \
                       —Aquí calló Rocco—. A ese Anselmo lo conozco.</p><p>Luego salió Rocco.</p>";
        assert_eq!(leads(spanish).as_deref(), Some("Rocco"));
    }
}
