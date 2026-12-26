//! The ways in which a book names somebody.

use std::collections::HashMap;

use readsonance_book::Book;

use super::tokens::{Case, Gap, Token, tokens};
use super::words::{self, Title};
use super::{Mention, Role, Spelling, story};

/// A word can be a name when it has a capital letter inside sentences at least once for this many
/// times that it is written in small letters.
const SMALL_PER_CAPITAL: u32 = 8;
/// The first word of a sentence always has a capital letter, so there the rule is harder.
const SMALL_PER_CAPITAL_AT_START: f32 = 0.25;
/// Most words between two parts of a name, as in "de la".
const MAX_PARTICLES: usize = 2;
/// Longest name, in words with a capital letter.
const MAX_WORDS: usize = 4;
/// A longer word, in bytes, is not a name.
const LONGEST_WORD: usize = 64;

/// How often a word is written in each way.
#[derive(Clone, Copy, Debug, Default)]
struct Use {
    small: u32,
    capital: u32,
}

/// A title and the words of a name, in small letters and without particles.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Name {
    pub(super) title: Option<Title>,
    pub(super) words: Vec<String>,
}

/// What the book says around a form of a name.
#[derive(Clone, Debug, Default)]
pub(super) struct Form {
    /// Each way to write it, with its title.
    pub(super) spellings: HashMap<String, Spelling>,
    pub(super) mentions: Vec<Mention>,
    /// Times that it has a title or does what only a person does.
    pub(super) as_person: u32,
    /// Times that it comes after a word such as "into".
    pub(super) as_place: u32,
    /// Times that it comes after an article.
    pub(super) with_article: u32,
}

/// Every form that can be a name, whether it is a person or not.
pub(super) fn forms(book: &Book) -> HashMap<Name, Form> {
    let uses = uses(book);
    let mut found = HashMap::new();
    for (section, paragraph) in story(book) {
        let tokens = tokens(paragraph);
        let mut index = 0;
        while index < tokens.len() {
            index = read(&tokens, index, &paragraph.text, section, &uses, &mut found);
        }
    }
    found
}

fn uses(book: &Book) -> HashMap<String, Use> {
    let mut uses: HashMap<String, Use> = HashMap::new();
    for (_, paragraph) in story(book) {
        for token in tokens(paragraph) {
            let counts = match (token.case, token.before) {
                (Case::Other, _) => (1, 0),
                (Case::Capital, Gap::Space | Gap::Pause) => (0, 1),
                _ => continue,
            };
            let uses = uses.entry(token.text.to_lowercase()).or_default();
            uses.small += counts.0;
            uses.capital += counts.1;
        }
    }
    uses
}

fn is_name(token: &Token, uses: &HashMap<String, Use>) -> bool {
    if token.case != Case::Capital || token.text.len() > LONGEST_WORD {
        return false;
    }
    let key = token.text.to_lowercase();
    if words::is_never_name(&key) || words::title(&key).is_some() {
        return false;
    }
    let Use { small, capital } = uses.get(&key).copied().unwrap_or_default();
    if token.before == Gap::Sentence {
        small as f32 <= capital as f32 * SMALL_PER_CAPITAL_AT_START && capital > 0
    } else {
        small <= capital * SMALL_PER_CAPITAL
    }
}

/// Reads the name that starts at a token, if there is one, and gives the next token to look at.
fn read(
    tokens: &[Token],
    index: usize,
    text: &str,
    section: u32,
    uses: &HashMap<String, Use>,
    found: &mut HashMap<Name, Form>,
) -> usize {
    let mut first = index;
    let mut title = None;
    while let Some(next) = words::title(&tokens[first].text.to_lowercase())
        && tokens
            .get(first + 1)
            .is_some_and(|token| token.before == Gap::Space)
    {
        // In "poor Mr. Hall", the second title says more.
        if title.is_none() || next != Title::Anybody {
            title = Some(next);
        }
        first += 1;
    }
    // "St. John" is one word of a name, because "John" is somebody else.
    let start = first;
    if words::is_saint(&tokens[first].text.to_lowercase())
        && tokens
            .get(first + 1)
            .is_some_and(|token| token.before == Gap::Space)
    {
        first += 1;
    }
    if !is_name(&tokens[first], uses) {
        return first + 1;
    }
    let mut last = first;
    let mut words = vec![written(text, &tokens[start], &tokens[first]).to_lowercase()];
    while words.len() < MAX_WORDS
        && let Some(next) = next_part(tokens, last, uses)
    {
        words.push(tokens[next].text.to_lowercase());
        last = next;
    }

    let form = found.entry(Name { title, words }).or_default();

    let previous = index.checked_sub(1).map(|index| &tokens[index]);
    let next = tokens.get(last + 1);
    let is_near = |gap: Gap| gap != Gap::Sentence;
    let has_verb = |is_verb: fn(&str) -> bool| {
        let is_verb =
            |token: &Token| token.case == Case::Other && is_verb(&token.text.to_lowercase());
        (is_near(tokens[index].before) && previous.is_some_and(is_verb))
            || next.is_some_and(|next| next.before == Gap::Space && is_verb(next))
    };
    // Somebody speaks to a person, as in "Come here, Jim."
    let is_called =
        tokens[index].before != Gap::Space && next.is_none_or(|next| next.before != Gap::Space);
    let is_person = title.is_some() || is_called || has_verb(words::is_person_verb);
    form.as_person += u32::from(is_person);
    let mention = Mention {
        section,
        offset: tokens[start].start,
        role: if tokens[index].is_said {
            Role::Named
        } else if has_verb(words::is_speech_verb) {
            Role::Speaks
        } else {
            Role::Present
        },
    };
    form.mentions.push(mention);
    let written = written(text, &tokens[index], &tokens[last]);
    let spelling = form.spellings.entry(written);
    let new = |text: &String| Spelling {
        text: text.clone(),
        count: 0,
        first: mention,
    };
    spelling.or_insert_with_key(new).count += 1;
    if let Some(previous) = previous
        && tokens[index].before == Gap::Space
    {
        let key = previous.text.to_lowercase();
        form.as_place += u32::from(words::is_before_place(&key));
        form.with_article += u32::from(words::is_article(&key));
    }
    last + 1
}

/// The next word of the same name, after particles such as "de la".
fn next_part(tokens: &[Token], last: usize, uses: &HashMap<String, Use>) -> Option<usize> {
    if tokens[last].is_possessive {
        return None;
    }
    for next in last + 1..=last + 1 + MAX_PARTICLES {
        let token = tokens.get(next)?;
        if token.before != Gap::Space {
            return None;
        }
        if is_name(token, uses) {
            return Some(next);
        }
        if !words::is_particle(&token.text.to_lowercase()) {
            return None;
        }
    }
    None
}

/// The text from the first to the last token, as the book writes it.
fn written(text: &str, first: &Token, last: &Token) -> String {
    // The tokens are parts of the same text.
    let place = |part: &str| part.as_ptr() as usize - text.as_ptr() as usize;
    text[place(first.text)..place(last.text) + last.text.len()].to_owned()
}
