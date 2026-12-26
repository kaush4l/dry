//! heard.rs: what the person said while a job went on, or sent an item back with: which items it held for.


use super::{Job, Sentence};

impl Job {
    /// What was said while it went on, and holds for this item: all but what is about another one alone, and
    /// what it was made for. Where it goes against "done when", that was written before it: this holds.
    pub(crate) fn said_since(&self, n: usize) -> Vec<&str> {
        self.since(n).into_iter().map(|sentence| self.said[sentence - 1].words.as_str()).collect()
    }

    /// The same, by their numbers.
    pub(crate) fn since(&self, n: usize) -> Vec<usize> {
        let made_for: Vec<usize> = self.made_for(n).collect();
        self.after(0, n).map(|(sentence, _)| sentence).filter(|sentence| !made_for.contains(sentence)).collect()
    }

    /// The sentences this item was made for: those it comes from, but for what it was sent back with.
    pub(crate) fn made_for(&self, n: usize) -> impl Iterator<Item = usize> {
        self.items[n - 1].from.iter().copied().filter(move |from| !self.is_sent_back_with(n, *from))
    }

    /// Whether this sentence came with this item as it was sent back, or with one of those the code made it of.
    fn is_sent_back_with(&self, n: usize, sentence: usize) -> bool {
        let item = &self.items[n - 1];
        self.said[sentence - 1].about.is_some_and(|about| about == n || (!item.of.is_empty() && item.from.contains(&sentence)))
    }

    fn after(&self, first: usize, n: usize) -> impl Iterator<Item = (usize, &str)> {
        let is_for = move |at: usize, sentence: &Sentence| sentence.at.is_some() && (sentence.about.is_none() || self.is_sent_back_with(n, at + 1));
        self.said.iter().enumerate().skip(first).filter(move |(at, sentence)| is_for(*at, sentence)).map(|(at, sentence)| (at + 1, sentence.words.as_str()))
    }
}
