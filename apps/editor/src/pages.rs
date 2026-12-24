use std::sync::Arc;

use assembler::{Field, FieldValue, Mark, PageChoice, PageOrigin, Watermark};

use crate::files::PageId;

/// The pages of the new document, in order, and which of them are selected.
#[derive(Default)]
pub struct Pages {
    items: Vec<Item>,
    /// Where a selection with Shift starts.
    anchor: usize,
}

#[derive(Clone)]
pub struct Item {
    pub choice: PageChoice,
    pub selected: bool,
}

impl Pages {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Makes a new list, with nothing selected.
    pub fn new(choices: Vec<PageChoice>) -> Self {
        let items = choices.into_iter().map(|choice| Item { choice, selected: false }).collect();
        Self { items, anchor: 0 }
    }

    /// Puts pages before the one that is now at `index`, and selects only them.
    pub fn insert(&mut self, index: usize, pages: &[PageId]) {
        self.items.iter_mut().for_each(|item| item.selected = false);
        let index = index.min(self.items.len());
        let new = pages.iter().map(|&page| {
            let mut choice = PageChoice::from(page);
            // What the user wrote in the form of a source is the same on all of its pages.
            if let Some(other) =
                self.items.iter().find(|item| same_source(item.choice.origin, page))
            {
                choice.filled = other.choice.filled.clone();
            }
            Item { choice, selected: true }
        });
        let new: Vec<_> = new.collect();
        self.items.splice(index..index, new);
        self.anchor = index;
    }

    /// How many pages come from a source.
    pub fn count_from(&self, source: usize) -> usize {
        let is_from = |page| matches!(page, PageOrigin::Source { source: it, .. } if it == source);
        self.items.iter().filter(|item| is_from(item.choice.origin)).count()
    }

    pub fn contains(&self, page: PageId) -> bool {
        self.items.iter().any(|item| item.choice.origin == page)
    }

    pub fn all(&self) -> Vec<PageChoice> {
        self.items.iter().map(|item| item.choice.clone()).collect()
    }

    pub fn selected(&self) -> Vec<PageChoice> {
        self.items.iter().filter(|item| item.selected).map(|item| item.choice.clone()).collect()
    }

    pub fn any_selected(&self) -> bool {
        self.items.iter().any(|item| item.selected)
    }

    /// What is on top of a page, to change it.
    pub fn marks_mut(&mut self, index: usize) -> &mut Vec<Mark> {
        Arc::make_mut(&mut self.items[index].choice.marks)
    }

    /// Writes something in a field of the page at `index`, and wherever else the field is.
    pub fn fill(&mut self, index: usize, field: &Field, value: FieldValue) {
        let choice = &self.items[index].choice;
        let page = choice.origin;
        let mut filled = choice.filled.clone();
        let values = Arc::make_mut(&mut filled);
        if value == field.value {
            values.remove(&field.id);
        } else {
            values.insert(field.id, value);
        }
        for item in self.items.iter_mut().filter(|item| same_source(item.choice.origin, page)) {
            item.choice.filled = filled.clone();
        }
    }

    /// Changes the watermark of all pages, or only of the selected ones.
    pub fn set_watermark(&mut self, watermark: Option<Arc<Watermark>>, only_selected: bool) {
        for item in self.items.iter_mut().filter(|item| item.selected || !only_selected) {
            item.choice.watermark = watermark.clone();
        }
    }

    pub fn select_none(&mut self) {
        self.items.iter_mut().for_each(|item| item.selected = false);
    }

    pub fn select_all(&mut self) {
        self.items.iter_mut().for_each(|item| item.selected = true);
    }

    pub fn select_only(&mut self, index: usize) {
        for (other, item) in self.items.iter_mut().enumerate() {
            item.selected = other == index;
        }
        self.anchor = index;
    }

    pub fn toggle(&mut self, index: usize) {
        self.items[index].selected ^= true;
        self.anchor = index;
    }

    /// Selects from the page that was last clicked to this one.
    pub fn select_to(&mut self, index: usize) {
        let range = self.anchor.min(index)..=self.anchor.max(index);
        for (other, item) in self.items.iter_mut().enumerate() {
            item.selected = range.contains(&other);
        }
    }

    pub fn turn_selected(&mut self) {
        for item in self.items.iter_mut().filter(|item| item.selected) {
            item.choice.quarter_turns = (item.choice.quarter_turns + 1) % 4;
        }
    }

    pub fn remove_selected(&mut self) {
        self.items.retain(|item| !item.selected);
        self.anchor = 0;
    }

    /// Puts the selected pages together, before the page that is now at `index`.
    pub fn move_selected(&mut self, index: usize) {
        let index = index.min(self.items.len());
        let before = self.items[..index].iter().filter(|item| !item.selected).count();
        let (selected, mut others): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.items).into_iter().partition(|item| item.selected);
        self.anchor = before;
        others.splice(before..before, selected);
        self.items = others;
    }

    pub fn move_selected_back(&mut self) {
        if let Some(first) = self.items.iter().position(|item| item.selected) {
            self.move_selected(first.saturating_sub(1));
        }
    }

    pub fn move_selected_forward(&mut self) {
        if let Some(last) = self.items.iter().rposition(|item| item.selected) {
            self.move_selected(last + 2);
        }
    }
}

fn same_source(a: PageId, b: PageId) -> bool {
    match (a, b) {
        (PageOrigin::Source { source: a, .. }, PageOrigin::Source { source: b, .. }) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(selected: &[usize]) -> Pages {
        let mut pages = Pages::default();
        pages.insert(0, &[0, 1, 2, 3, 4].map(|page| PageOrigin::Source { source: 0, page }));
        pages.items.iter_mut().for_each(|item| item.selected = false);
        selected.iter().for_each(|&index| pages.toggle(index));
        pages
    }

    fn number(choice: &PageChoice) -> usize {
        match choice.origin {
            PageOrigin::Source { page, .. } => page,
            PageOrigin::Blank { .. } => unreachable!("the tests have none"),
        }
    }

    fn order(pages: &Pages) -> Vec<usize> {
        pages.items.iter().map(|item| number(&item.choice)).collect()
    }

    #[test]
    fn moves_the_selection_together() {
        let mut pages = pages(&[0, 3]);
        pages.move_selected(2);
        assert_eq!(order(&pages), [1, 0, 3, 2, 4]);
        pages.move_selected(5);
        assert_eq!(order(&pages), [1, 2, 4, 0, 3]);
        pages.move_selected(0);
        assert_eq!(order(&pages), [0, 3, 1, 2, 4]);
    }

    #[test]
    fn inserts_and_selects_the_new_pages() {
        let mut pages = pages(&[0]);
        pages.insert(2, &[7, 8].map(|page| PageOrigin::Source { source: 1, page }));
        assert_eq!(order(&pages), [0, 1, 7, 8, 2, 3, 4]);
        let selected: Vec<_> = pages.selected().iter().map(number).collect();
        assert_eq!(selected, [7, 8]);
        assert_eq!((pages.count_from(0), pages.count_from(1)), (5, 2));
        assert!(pages.contains(PageOrigin::Source { source: 1, page: 8 }));
        assert!(!pages.contains(PageOrigin::Source { source: 0, page: 8 }));
    }

    #[test]
    fn fills_in_fields_on_all_the_pages_of_a_source() {
        let text = |text: &str| FieldValue::Text(text.to_owned());
        let field = Field {
            id: (7, 0),
            name: String::new(),
            area: [0.0; 4],
            kind: assembler::FieldKind::Text { multiline: false, max_length: None },
            size: None,
            alignment: 0,
            value: text("old"),
        };
        let mut pages = pages(&[]);
        let other = PageOrigin::Source { source: 1, page: 0 };
        pages.insert(0, &[other, PageOrigin::Blank { width: 5, height: 5 }]);
        pages.fill(3, &field, text("new"));
        pages.insert(0, &[PageOrigin::Source { source: 0, page: 9 }]);
        let filled: Vec<_> = pages.items.iter().map(|item| item.choice.filled.len()).collect();
        assert_eq!(filled, [1, 0, 0, 1, 1, 1, 1, 1]);
        // The value of the file is no change.
        pages.fill(4, &field, text("old"));
        assert!(pages.items.iter().all(|item| item.choice.filled.is_empty()));
    }

    #[test]
    fn moves_one_step_and_stops_at_the_ends() {
        let mut pages = pages(&[1]);
        pages.move_selected_back();
        pages.move_selected_back();
        assert_eq!(order(&pages), [1, 0, 2, 3, 4]);
        for _ in 0..6 {
            pages.move_selected_forward();
        }
        assert_eq!(order(&pages), [0, 2, 3, 4, 1]);
    }

    #[test]
    fn selects_ranges_in_both_directions() {
        let mut pages = pages(&[]);
        pages.select_only(3);
        pages.select_to(1);
        let selected: Vec<_> = pages.selected().iter().map(number).collect();
        assert_eq!(selected, [1, 2, 3]);
        pages.select_to(4);
        let selected: Vec<_> = pages.selected().iter().map(number).collect();
        assert_eq!(selected, [3, 4]);
    }

    #[test]
    fn turns_and_removes_only_the_selection() {
        let mut pages = pages(&[2]);
        (0..5).for_each(|_| pages.turn_selected());
        assert_eq!(pages.items[2].choice.quarter_turns, 1);
        assert_eq!(pages.items[1].choice.quarter_turns, 0);
        pages.remove_selected();
        assert_eq!(order(&pages), [0, 1, 3, 4]);
    }
}
