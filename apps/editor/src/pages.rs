use assembler::PageChoice;

/// The pages of the new document, in order, and which of them are selected.
#[derive(Default)]
pub struct Pages {
    items: Vec<Item>,
    /// Where a selection with Shift starts.
    anchor: usize,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub choice: PageChoice,
    pub selected: bool,
}

impl Pages {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Adds every page of a source at the end.
    pub fn add_source(&mut self, source: usize, page_count: usize) {
        self.items.extend((0..page_count).map(|page| Item {
            choice: PageChoice { source, page, quarter_turns: 0 },
            selected: false,
        }));
    }

    pub fn all(&self) -> Vec<PageChoice> {
        self.items.iter().map(|item| item.choice).collect()
    }

    pub fn selected(&self) -> Vec<PageChoice> {
        self.items.iter().filter(|item| item.selected).map(|item| item.choice).collect()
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
            self.items.iter().partition(|item| item.selected);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(selected: &[usize]) -> Pages {
        let mut pages = Pages::default();
        pages.add_source(0, 5);
        selected.iter().for_each(|&index| pages.toggle(index));
        pages
    }

    fn order(pages: &Pages) -> Vec<usize> {
        pages.items.iter().map(|item| item.choice.page).collect()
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
        let selected: Vec<_> = pages.selected().iter().map(|choice| choice.page).collect();
        assert_eq!(selected, [1, 2, 3]);
        pages.select_to(4);
        let selected: Vec<_> = pages.selected().iter().map(|choice| choice.page).collect();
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
