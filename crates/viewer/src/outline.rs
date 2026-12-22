use std::collections::HashSet;

use egui::{Button, Label, RichText, Role, ScrollArea, Sense, Ui, WidgetInfo, vec2};
use engine::{OutlineItem, Place};
use language::{fill, texts};

use crate::icons::{Icon, icon_button};
use crate::style::{SEMIBOLD, family};

/// The panel with the chapters of a document.
#[derive(Default)]
pub struct Outline {
    items: Vec<OutlineItem>,
    /// The items whose inner items are on display.
    open: HashSet<usize>,
    /// The item that was current in the last frame.
    current: Option<usize>,
}

impl Outline {
    pub fn new(items: Vec<OutlineItem>) -> Self {
        // Start with the sections of every chapter, unless there are too many to see at a glance.
        const GLANCE: usize = 40;
        let count = |depth| items.iter().filter(|item| item.depth <= depth).count();
        let open = if count(1) <= GLANCE || count(0) == 1 {
            (0..items.len()).filter(|&index| items[index].depth == 0).collect()
        } else {
            HashSet::new()
        };
        Self { items, open, current: None }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Shows the items, and returns the place of the one that was clicked. `position` is the place
    /// that the user is reading.
    pub fn show(&mut self, ui: &mut Ui, position: Place) -> Option<Place> {
        const INDENT: f32 = 14.0;

        let current = self.at(position);
        if current != self.current {
            self.current = current;
            self.open_parents(current);
        }

        let mut clicked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // The depth of the closed item that hides the ones after it.
            let mut hidden_below = usize::MAX;
            for index in 0..self.items.len() {
                let item = &self.items[index];
                if item.depth > hidden_below {
                    continue;
                }
                hidden_below = usize::MAX;
                let has_inner =
                    self.items.get(index + 1).is_some_and(|next| next.depth > item.depth);
                let is_open = self.open.contains(&index);
                if has_inner && !is_open {
                    hidden_below = item.depth;
                }

                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(INDENT * item.depth.min(8) as f32);
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if has_inner {
                            let (icon, label) = if is_open {
                                (Icon::Open, &texts().collapse)
                            } else {
                                (Icon::Closed, &texts().expand)
                            };
                            let arrow = icon_button(ui, true, icon, label);
                            if arrow.clicked() && !self.open.remove(&index) {
                                self.open.insert(index);
                            }
                        } else {
                            ui.allocate_exact_size(vec2(32.0, 28.0), Sense::hover());
                        }
                        let title =
                            if item.title.is_empty() { &texts().untitled } else { &item.title };
                        let mut text = RichText::new(title);
                        if current == Some(index) {
                            text = text.family(family(SEMIBOLD));
                        }
                        let Some(place) = item.place else {
                            ui.add(Label::new(text.weak()).truncate());
                            return;
                        };
                        let width = ui.available_width();
                        let button = Button::new(text)
                            .selected(current == Some(index))
                            .frame_when_inactive(current == Some(index))
                            .truncate()
                            .right_text("")
                            .min_size(vec2(width, 28.0));
                        let button = ui.add(button);
                        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
                        if button.clicked() {
                            clicked = Some(place);
                        }
                        button.on_hover_text(format!(
                            "{title}\n{}",
                            fill(&texts().page_number, &[("number", &(place.page + 1))])
                        ));
                    });
                });
            }
        });
        clicked
    }

    /// The last item that starts at or before a place.
    fn at(&self, position: Place) -> Option<usize> {
        let started = |(index, item): (usize, &OutlineItem)| {
            item.place.filter(|place| *place <= position).map(|place| (index, place))
        };
        self.items
            .iter()
            .enumerate()
            .filter_map(started)
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).expect("places are finite"))
            .map(|(index, _)| index)
    }

    fn open_parents(&mut self, item: Option<usize>) {
        let Some(item) = item else { return };
        let mut depth = self.items[item].depth;
        for index in (0..item).rev() {
            if self.items[index].depth < depth {
                depth = self.items[index].depth;
                self.open.insert(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline() -> Outline {
        let item = |depth, page, top| OutlineItem {
            title: String::new(),
            depth,
            place: Some(Place { page, top }),
        };
        Outline::new(vec![item(0, 0, 50.0), item(1, 1, 0.0), item(2, 1, 300.0), item(0, 4, 0.0)])
    }

    #[test]
    fn finds_what_the_user_is_reading() {
        let outline = outline();
        assert_eq!(outline.at(Place { page: 0, top: 10.0 }), None);
        assert_eq!(outline.at(Place { page: 0, top: 50.0 }), Some(0));
        assert_eq!(outline.at(Place { page: 1, top: 299.0 }), Some(1));
        assert_eq!(outline.at(Place { page: 3, top: 0.0 }), Some(2));
        assert_eq!(outline.at(Place { page: 9, top: 0.0 }), Some(3));
    }

    #[test]
    fn opens_the_chapters_around_an_item() {
        let mut outline = outline();
        assert_eq!(outline.open, HashSet::from([0, 3]));
        outline.open.clear();
        outline.open_parents(Some(2));
        assert_eq!(outline.open, HashSet::from([0, 1]));
    }
}
