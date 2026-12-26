//! Joins the forms that name the same person.

use std::collections::{BTreeMap, HashMap};

use super::forms::{Form, Name};
use super::words::Title;

/// A form belongs to a longer name when it has at least this share of the longer names with the
/// same word.
const CLEAR_SHARE: f32 = 0.6;
/// The other members of a family count when they have at least this share of the titles.
const FAMILY_SHARE: f32 = 0.05;
/// The surname without a title belongs to one member of the family with this share of the titles.
const HEAD_SHARE: f32 = 0.7;
/// A longer name that is rarer than this share of a surname says little about it. "Lucinda de
/// Cardenio" can be two persons.
const LEAST_LONG_SHARE: f32 = 0.01;
/// The most forms that are compared. A long novel has fewer, and the time grows with their square.
const MOST_FORMS: usize = 3_000;

/// Groups of forms, where each one names one person.
pub(super) fn join(forms: HashMap<Name, Form>) -> Vec<Vec<(Name, Form)>> {
    let mut forms: Vec<(Name, Form)> = forms.into_iter().collect();
    if forms.len() > MOST_FORMS {
        // The rarest names are not characters.
        forms.sort_by(|(name, form), (other, more)| {
            let count = more.mentions.len().cmp(&form.mentions.len());
            count.then_with(|| name.cmp(other))
        });
        forms.truncate(MOST_FORMS);
    }
    forms.sort_by(|left, right| left.0.cmp(&right.0));
    let mut groups = Groups {
        parents: (0..forms.len()).collect(),
        forms: &forms,
    };
    groups.join_long_names();
    groups.join_endings();
    let singles = groups.join_titles();
    groups.join_first_names(&singles);
    groups.join_surnames(&singles);
    let parents: Vec<usize> = (0..forms.len()).map(|form| groups.root(form)).collect();

    let mut joined: BTreeMap<usize, Vec<(Name, Form)>> = BTreeMap::new();
    for (parent, form) in parents.into_iter().zip(forms) {
        joined.entry(parent).or_default().push(form);
    }
    joined.into_values().collect()
}

/// The forms with one word.
struct Single<'a> {
    word: &'a str,
    /// The form that the word alone belongs to.
    main: usize,
    /// Several members of a family use it about equally.
    is_shared: bool,
}

struct Groups<'a> {
    /// The parent of each form. The first one of a group is its own parent.
    parents: Vec<usize>,
    forms: &'a [(Name, Form)],
}

impl<'a> Groups<'a> {
    fn root(&self, form: usize) -> usize {
        let mut form = form;
        while self.parents[form] != form {
            form = self.parents[form];
        }
        form
    }

    fn join(&mut self, left: usize, right: usize) {
        let (left, right) = (self.root(left), self.root(right));
        self.parents[left.max(right)] = left.min(right);
    }

    fn words(&self, form: usize) -> &'a [String] {
        &self.forms[form].0.words
    }

    fn count(&self, form: usize) -> f32 {
        self.forms[form].1.mentions.len() as f32
    }

    /// Whether the titles of two groups can belong to one person.
    fn agree(&self, left: usize, right: usize) -> bool {
        let is_man = |form| {
            let root = self.root(form);
            let count = |wanted: fn(Title) -> bool| -> f32 {
                (0..self.forms.len())
                    .filter(|form| self.root(*form) == root)
                    .filter(|form| self.forms[*form].0.title.is_some_and(wanted))
                    .map(|form| self.count(form))
                    .sum()
            };
            let men = count(|title| title == Title::Man);
            let women = count(|title| matches!(title, Title::Woman | Title::Young));
            (men != women).then_some(men > women)
        };
        match (is_man(left), is_man(right)) {
            (Some(left), Some(right)) => left == right,
            _ => true,
        }
    }

    /// Joins "Elizabeth Bennet", "Miss Elizabeth Bennet" and "Elizabeth Anne Bennet".
    fn join_long_names(&mut self) {
        let mut by_first: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for form in 0..self.forms.len() {
            if let [first, _, ..] = self.words(form) {
                by_first.entry(first).or_default().push(form);
            }
        }
        for same in by_first.values() {
            for (index, left) in same.iter().enumerate() {
                for right in &same[index + 1..] {
                    let (short, long) = (self.words(*left), self.words(*right));
                    let is_part = |short: &[String], long: &[String]| {
                        short.iter().all(|word| long.contains(word))
                    };
                    if is_part(short, long) || is_part(long, short) {
                        self.join(*left, *right);
                    }
                }
            }
        }
    }

    /// Joins "Long John Silver" and "John Silver".
    fn join_endings(&mut self) {
        let names: HashMap<&[String], usize> = (0..self.forms.len())
            .map(|form| (self.words(form), form))
            .collect();
        for form in 0..self.forms.len() {
            let words = self.words(form);
            for start in 1..words.len().saturating_sub(1) {
                if let Some(ending) = names.get(&words[start..]) {
                    self.join(form, *ending);
                }
            }
        }
    }

    /// Joins "Mr. Darcy" and "Darcy", but not "Mrs. Bennet" and "Mr. Bennet".
    fn join_titles(&mut self) -> Vec<Single<'a>> {
        let mut by_word: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for form in 0..self.forms.len() {
            if let [word] = self.words(form) {
                by_word.entry(word).or_default().push(form);
            }
        }
        let mut singles = Vec::with_capacity(by_word.len());
        for (word, same) in by_word {
            let title = |form: &usize| self.forms[*form].0.title;
            let (mut members, others): (Vec<usize>, Vec<usize>) = same
                .iter()
                .partition(|form| title(form).is_some_and(|title| title != Title::Anybody));
            members.sort_by(|left, right| self.count(*right).total_cmp(&self.count(*left)));
            let titled: f32 = members.iter().map(|form| self.count(*form)).sum();
            let main = members.first().or(others.first()).copied();
            let Some(main) = main else { continue };
            for form in others {
                self.join(form, main);
            }
            let least = (titled * FAMILY_SHARE).max(2.0);
            for form in &members {
                if self.count(*form) < least {
                    self.join(*form, main);
                }
            }
            singles.push(Single {
                word,
                main,
                is_shared: !members.is_empty() && self.count(main) < titled * HEAD_SHARE,
            });
        }
        singles
    }

    /// The long names for which `wanted` is true, joined, with the clear winner.
    fn clear_name(&self, wanted: impl Fn(&[String]) -> bool) -> Option<(usize, f32)> {
        let mut counts: BTreeMap<usize, f32> = BTreeMap::new();
        for form in 0..self.forms.len() {
            let words = self.words(form);
            if words.len() > 1 && wanted(words) {
                *counts.entry(self.root(form)).or_default() += self.count(form);
            }
        }
        let total: f32 = counts.values().sum();
        let (form, count) = counts
            .into_iter()
            .max_by(|left, right| left.1.total_cmp(&right.1))?;
        (count >= total * CLEAR_SHARE).then_some((form, count))
    }

    fn join_first_names(&mut self, singles: &[Single]) {
        for single in singles.iter().filter(|single| !single.is_shared) {
            let name = self.clear_name(|words| words[0] == single.word);
            if let Some((name, _)) = name
                && self.agree(name, single.main)
            {
                self.join(name, single.main);
            }
        }
    }

    fn join_surnames(&mut self, singles: &[Single]) {
        for single in singles.iter().filter(|single| !single.is_shared) {
            let is_surname = |words: &[String]| words[1..].iter().any(|word| word == single.word);
            if self.clear_name(|words| words[0] == single.word).is_some() {
                continue;
            }
            if let Some((name, count)) = self.clear_name(is_surname)
                && count >= (self.count(single.main) * LEAST_LONG_SHARE).max(2.0)
                && self.agree(name, single.main)
            {
                self.join(name, single.main);
            }
        }
    }
}
