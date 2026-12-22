//! Undo and redo.

use assembler::{PageChoice, PageOrigin};

/// How many changes can be undone. Pages are small and share their marks.
const MAX_CHANGES: usize = 200;

/// The final document as it was before.
#[derive(Default)]
pub struct History {
    now: Vec<PageChoice>,
    before: Vec<Vec<PageChoice>>,
    after: Vec<Vec<PageChoice>>,
}

impl History {
    pub fn new(pages: Vec<PageChoice>) -> Self {
        Self { now: pages, ..Self::default() }
    }

    /// Takes note of a change, if there is one.
    pub fn record(&mut self, pages: Vec<PageChoice>) {
        if pages != self.now {
            self.before.push(std::mem::replace(&mut self.now, pages));
            self.after.clear();
            if self.before.len() > MAX_CHANGES {
                self.before.remove(0);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }

    pub fn undo(&mut self) -> Option<Vec<PageChoice>> {
        let pages = self.before.pop()?;
        self.after.push(std::mem::replace(&mut self.now, pages));
        Some(self.now.clone())
    }

    pub fn redo(&mut self) -> Option<Vec<PageChoice>> {
        let pages = self.after.pop()?;
        self.before.push(std::mem::replace(&mut self.now, pages));
        Some(self.now.clone())
    }

    /// Forgets the changes with pages of a source, which is gone.
    pub fn forget(&mut self, source: usize) {
        let is_from = |page: &PageChoice| matches!(page.origin, PageOrigin::Source { source: it, .. } if it == source);
        let uses = |pages: &Vec<PageChoice>| pages.iter().any(is_from);
        for list in [&mut self.before, &mut self.after] {
            // What is beyond such a change can't be reached any more.
            let last = list.iter().rposition(uses);
            list.drain(..last.map_or(0, |last| last + 1));
        }
    }
}
