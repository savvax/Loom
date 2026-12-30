use crate::letters::{Letters, composed};
use std::{borrow::Cow, collections::HashSet};

pub struct WordList(HashSet<Vec<u16>>);

impl WordList {
    pub fn new(given: Vec<&[u16]>) -> Self {
        Self(given.into_iter().map(|word| whole(word).into_owned()).collect())
    }

    pub fn contains(&self, word: &[u16]) -> bool {
        self.0.contains(word)
    }
}

pub struct Listed<'a> {
    pub ignored: &'a WordList,
    pub learned: &'a WordList,
}

impl Listed<'_> {
    pub fn contains(&self, word: &[u16]) -> bool {
        self.ignored.contains(word)
            || self.learned.contains(word)
            || !self.learned.0.is_empty()
                && lowered_start(word).is_some_and(|lowered| self.learned.contains(&lowered))
    }
}

fn whole(word: &[u16]) -> Cow<'_, [u16]> {
    if word.iter().any(|letter| (0x300..=0x36F).contains(letter)) {
        Cow::Owned(composed(word.iter().copied()))
    } else {
        Cow::Borrowed(word)
    }
}

fn lowered_start(word: &[u16]) -> Option<Vec<u16>> {
    let (&first, rest) = word.split_first()?;
    let letters = Letters::usual();
    let low = letters.lower(first);
    if low == first || rest.iter().any(|&letter| letters.lower(letter) != letter) {
        return None;
    }
    let mut lowered = word.to_vec();
    lowered[0] = low;
    Some(lowered)
}
