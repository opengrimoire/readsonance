use std::ops::Range;

use readsonance_book::{Book, Locator};
use readsonance_scenes::{CueSheet, Impression, Passage, cue_sheet, passages};

/// The analysis of one book: what is read, and what comes next.
pub(crate) struct Job {
    book: Book,
    passages: Vec<Passage>,
    impressions: Vec<Option<Impression>>,
    /// The passage of the person.
    here: usize,
    /// Passages that are read but not stored.
    unsaved: Vec<usize>,
}

impl Job {
    /// Starts at a place, with the impressions that an earlier run stored.
    pub(crate) fn new(book: Book, place: Option<&Locator>, stored: &[(u32, Vec<u8>)]) -> Self {
        let passages = passages(&book);
        let mut impressions = vec![None; passages.len()];
        for (index, bytes) in stored {
            if let Some(slot) = impressions.get_mut(*index as usize) {
                *slot = Impression::from_bytes(bytes);
            }
        }
        let mut job = Self {
            book,
            passages,
            impressions,
            here: 0,
            unsaved: Vec::new(),
        };
        if let Some(place) = place {
            job.move_to(place);
        }
        job
    }

    /// Follows the person. A place between two passages belongs to the next one.
    pub(crate) fn move_to(&mut self, place: &Locator) {
        let here = self.passages.partition_point(|passage| {
            (passage.section, passage.end) <= (place.section, place.offset)
        });
        self.here = here.min(self.passages.len().saturating_sub(1));
    }

    /// The next passage to read: from the person to the end, and then from the start.
    pub(crate) fn next(&self) -> Option<(usize, &Passage)> {
        (self.here..self.passages.len())
            .chain(0..self.here)
            .find(|index| self.impressions[*index].is_none())
            .map(|index| (index, &self.passages[index]))
    }

    pub(crate) fn keep(&mut self, index: usize, impression: Impression) {
        self.impressions[index] = Some(impression);
        self.unsaved.push(index);
    }

    /// The part of the words that is read, from 0 to 1.
    pub(crate) fn done(&self) -> f32 {
        let words = |all: bool| -> usize {
            self.passages
                .iter()
                .zip(&self.impressions)
                .filter(|(_, impression)| all || impression.is_some())
                .map(|(passage, _)| passage.words)
                .sum()
        };
        match words(true) {
            0 => 1.0,
            total => words(false) as f32 / total as f32,
        }
    }

    /// How many passages are not stored.
    pub(crate) fn unsaved(&self) -> usize {
        self.unsaved.len()
    }

    /// The impressions that are not stored, in the form of the library. After this they count as
    /// stored.
    pub(crate) fn take_unsaved(&mut self) -> Vec<(u32, Vec<u8>)> {
        std::mem::take(&mut self.unsaved)
            .into_iter()
            .filter_map(|index| {
                let bytes = self.impressions[index].as_ref()?.to_bytes();
                Some((u32::try_from(index).ok()?, bytes))
            })
            .collect()
    }

    /// The scenes of the part that is read around the person. It is empty after a jump to a part
    /// that is not read.
    pub(crate) fn cues(&self) -> CueSheet {
        let part = self.read_part();
        let impressions: Vec<Impression> = self.impressions[part.clone()]
            .iter()
            .flatten()
            .cloned()
            .collect();
        cue_sheet(&self.book, &self.passages[part], &impressions)
    }

    /// How many words are ready from the person on, without a gap. A book that is ready to its end
    /// has no limit.
    pub(crate) fn words_ahead(&self) -> usize {
        let end = self.read_part().end;
        if end == self.passages.len() {
            return usize::MAX;
        }
        self.passages[self.here..end]
            .iter()
            .map(|passage| passage.words)
            .sum()
    }

    /// The passages without a gap around the person.
    fn read_part(&self) -> Range<usize> {
        let is_read = |index: &usize| self.impressions[*index].is_some();
        let end = (self.here..self.passages.len())
            .find(|index| !is_read(index))
            .unwrap_or(self.passages.len());
        if end == self.here {
            return self.here..self.here;
        }
        let start = (0..self.here)
            .rev()
            .find(|index| !is_read(index))
            .map_or(0, |gap| gap + 1);
        start..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{calm, text_of};

    fn at(section: u32, offset: u32) -> Locator {
        Locator {
            section,
            offset,
            context: 0,
        }
    }

    /// Reads the next passages and returns their indexes.
    fn read(job: &mut Job, count: usize) -> Vec<usize> {
        (0..count)
            .map_while(|_| {
                let (index, _) = job.next()?;
                job.keep(index, calm());
                Some(index)
            })
            .collect()
    }

    #[test]
    fn reads_from_the_person_to_the_end_and_then_the_start() {
        let mut job = Job::new(text_of(2, 3), Some(&at(1, 0)), &[]);
        assert_eq!(read(&mut job, 2), [3, 4]);
        assert!((job.done() - 1.0 / 3.0).abs() < 0.01);
        job.move_to(&at(0, 500));
        assert_eq!(read(&mut job, 9), [1, 2, 5, 0]);
        assert!(job.next().is_none());
        assert_eq!(job.unsaved(), 6);
        assert_eq!(job.take_unsaved().len(), 6);
        assert_eq!(job.unsaved(), 0);
    }

    #[test]
    fn the_scenes_cover_only_the_part_around_the_person() {
        let mut job = Job::new(text_of(1, 6), Some(&at(0, 500)), &[]);
        assert!(job.cues().scenes.is_empty());
        read(&mut job, 2);
        let words = |job: &Job| -> u32 { job.cues().scenes.iter().map(|scene| scene.words).sum() };
        assert_eq!(words(&job), 200);
        job.move_to(&at(0, 0));
        assert_eq!(words(&job), 0);
        read(&mut job, 1);
        assert_eq!(words(&job), 300);
    }

    #[test]
    fn continues_with_the_stored_part() {
        let stored = [
            (0, calm().to_bytes()),
            (1, vec![1]),
            (99, calm().to_bytes()),
        ];
        let mut job = Job::new(text_of(1, 3), None, &stored);
        assert_eq!(read(&mut job, 9), [1, 2], "a damaged row is read again");
    }

    #[test]
    fn a_book_without_text_is_complete() {
        let mut job = Job::new(text_of(1, 0), Some(&at(0, 9)), &[]);
        assert!(job.next().is_none());
        assert!((job.done() - 1.0).abs() < f32::EPSILON);
        assert!(job.cues().scenes.is_empty());
        assert!(job.take_unsaved().is_empty());
    }
}
