//! A picture for each category: the cover of the first list or song YouTube Music puts on
//! that category's own page. Asked for as tiles come on screen, a few at a time, and kept
//! while the app runs.

use std::collections::{HashMap, HashSet};

use crate::backend::{Backend, Req};
use crate::model::{Card, Shelf, ShelfKind, Target};

/// Pages asked for at once, so a screenful of categories doesn't ask for them all together.
const AT_ONCE: usize = 3;

#[derive(Default)]
pub struct MoodArt {
    /// By the category's params. `None`: asked, and its page had no picture.
    got: HashMap<String, Option<Card>>,
    asking: HashSet<String>,
    wanted: Vec<String>,
}

impl MoodArt {
    /// The category's card, if it's here; wanted otherwise.
    pub fn get(&mut self, params: &str) -> Option<&Card> {
        if !self.got.contains_key(params) && !self.asking.contains(params) && !self.wanted.iter().any(|p| p == params) {
            self.wanted.push(params.to_owned());
        }
        self.got.get(params).and_then(Option::as_ref)
    }

    /// The next ones to ask for, in the order they were wanted.
    fn next(&mut self) -> Vec<String> {
        let n = AT_ONCE.saturating_sub(self.asking.len()).min(self.wanted.len());
        let next: Vec<String> = self.wanted.drain(..n).collect();
        self.asking.extend(next.iter().cloned());
        next
    }

    /// Asks for what the page just drawn wanted.
    pub fn pump(&mut self, backend: &Backend) {
        for params in self.next() {
            backend.request(Req::MoodArt(params));
        }
    }

    pub fn arrived(&mut self, params: String, card: Option<Card>) {
        self.asking.remove(&params);
        self.got.insert(params, card);
    }
}

/// The card that stands for a category: its first playlist or album with a picture, or the
/// first picture there is.
pub fn pick(shelves: &[Shelf]) -> Option<Card> {
    let cards = || shelves.iter().flat_map(|s| match &s.kind {
        ShelfKind::Cards(c) => c.as_slice(),
        ShelfKind::Songs { .. } => &[],
    });
    let pictured = |c: &&Card| !c.round && !c.thumbs.is_empty();
    cards().filter(pictured).find(|c| matches!(c.target, Target::Playlist(_) | Target::Album(_))).or_else(|| cards().find(pictured)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_a_few_at_a_time_and_each_only_once() {
        let mut art = MoodArt::default();
        for p in ["a", "b", "c", "d", "a"] {
            assert!(art.get(p).is_none());
        }
        assert_eq!(art.next(), ["a", "b", "c"]);
        assert!(art.next().is_empty());
        art.arrived("a".into(), None);
        assert!(art.get("a").is_none());
        assert_eq!(art.next(), ["d"]);
    }
}
