//! The options to put a watermark on the pages.

use std::sync::Arc;

use assembler::{Color, Picture, Stamp, Watermark};
use eframe::egui::{self, Context, Id, Modal, Rect, Sense, Slider, Ui, Vec2, vec2};
use language::texts;

use crate::form;
use crate::marking::{COLORS, ask_for_image, colors};
use crate::menus::Action;
use crate::{Editor, View};

/// The side of the page that shows how it will look.
const PREVIEW: f32 = 300.0;

pub struct WatermarkOptions {
    /// Which of the two below to use.
    is_image: bool,
    text: String,
    color: Color,
    picture: Option<Arc<Picture>>,
    width: f32,
    angle: f32,
    opacity: f32,
    only_selected: bool,
    /// The page that shows how it will look.
    page: usize,
    /// The text should get the keyboard.
    focus: bool,
}

impl WatermarkOptions {
    fn new(page: usize, only_selected: bool) -> Self {
        Self {
            is_image: false,
            text: String::new(),
            color: [120, 120, 120],
            picture: None,
            width: 0.8,
            angle: 45.0,
            opacity: 0.3,
            only_selected,
            page,
            focus: true,
        }
    }

    /// Goes on with a watermark that is there.
    fn load(&mut self, watermark: &Watermark) {
        (self.width, self.angle, self.opacity) =
            (watermark.width, watermark.angle, watermark.opacity);
        match &watermark.stamp {
            Stamp::Text { text, color } => (self.text, self.color) = (text.clone(), *color),
            Stamp::Image(picture) => {
                self.is_image = true;
                self.picture = Some(picture.clone());
            }
        }
    }

    /// The watermark, once there is enough for one.
    fn watermark(&self) -> Option<Watermark> {
        let stamp = if self.is_image {
            Stamp::Image(self.picture.clone()?)
        } else {
            let text = self.text.trim();
            if text.is_empty() {
                return None;
            }
            Stamp::Text { text: text.to_owned(), color: self.color }
        };
        let Self { width, angle, opacity, .. } = *self;
        Some(Watermark { stamp, width, angle, opacity })
    }

    fn show(&mut self, ui: &mut Ui, any_selected: bool) {
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.is_image, false, &texts().text);
            ui.radio_value(&mut self.is_image, true, &texts().image);
        });
        if !self.is_image {
            let edit = egui::TextEdit::singleline(&mut self.text)
                .hint_text(&texts().write_here)
                .desired_width(f32::INFINITY);
            let edit = ui.add(edit);
            if std::mem::take(&mut self.focus) {
                edit.request_focus();
            }
            ui.horizontal(|ui| colors(ui, &COLORS, &mut self.color));
        }
        ui.add_space(4.0);
        ui.add(part(&mut self.width, 0.1).text(&texts().size));
        ui.add(part(&mut self.opacity, 0.05).text(&texts().opacity));
        ui.add(
            Slider::new(&mut self.angle, -90.0..=90.0).integer().suffix("°").text(&texts().angle),
        );
        ui.add_space(4.0);
        ui.radio_value(&mut self.only_selected, false, &texts().all_pages);
        ui.add_enabled_ui(any_selected, |ui| {
            ui.radio_value(&mut self.only_selected, true, &texts().selected_pages);
        });
    }
}

/// Chooses a part of something, shown as a percentage.
fn part(value: &mut f32, from: f32) -> Slider<'_> {
    Slider::new(value, from..=1.0)
        .custom_formatter(|value, _| format!("{:.0} %", value * 100.0))
        .custom_parser(|text| {
            text.trim_end_matches(['%', ' ']).parse::<f64>().ok().map(|part| part / 100.0)
        })
}

impl Editor {
    pub(crate) fn open_watermark(&mut self) {
        self.leave_mark();
        let items = self.pages.items();
        let selected = items.iter().position(|item| item.selected);
        let current = if self.view == View::Column { self.column.current } else { 0 };
        let page = selected.unwrap_or(current).min(items.len() - 1);
        // Clicking on a page selects it, which does not mean that the watermark is only for it.
        let several = items.iter().filter(|item| item.selected).count() > 1;
        let mut options = WatermarkOptions::new(page, several);
        let old = items[page].choice.watermark.as_ref();
        if let Some(old) = old.or(items.iter().find_map(|item| item.choice.watermark.as_ref())) {
            options.load(old);
        }
        self.watermark = Some(options);
    }

    pub(crate) fn choose_watermark_image(&mut self) {
        if let Some(path) = ask_for_image() {
            self.use_watermark_image(&path);
        }
    }

    /// Reads the image for the watermark whose options are open.
    pub fn use_watermark_image(&mut self, path: &std::path::Path) {
        let picture = self.read_image(path);
        if let Some(options) = &mut self.watermark
            && let Some(picture) = picture
        {
            options.is_image = true;
            options.picture = Some(picture);
        }
    }

    pub(crate) fn ask_watermark(&mut self, ctx: &Context) {
        let Some(mut options) = self.watermark.take() else { return };
        let any_selected = self.pages.any_selected();
        let any_there = self.pages.items().iter().any(|item| item.choice.watermark.is_some());
        let (mut apply, mut remove, mut cancel, mut image) = (false, false, false, false);
        let modal = Modal::new(Id::unique("watermark")).show(ctx, |ui| {
            ui.heading(&texts().watermark);
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                self.watermark_preview(ui, &options);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(280.0);
                    options.show(ui, any_selected);
                    if options.is_image {
                        image = ui.button(&texts().choose_image).clicked();
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let ready = options.watermark().is_some();
                apply = ui.add_enabled(ready, egui::Button::new(&texts().apply)).clicked();
                if any_there {
                    remove = ui.button(&texts().remove_watermark).clicked();
                }
                cancel = ui.button(&texts().cancel).clicked();
            });
        });
        if image {
            self.chosen.set(Action::WatermarkImage);
        }
        if apply {
            self.pages.set_watermark(options.watermark().map(Arc::new), options.only_selected);
        } else if remove {
            self.pages.set_watermark(None, options.only_selected);
        } else if !cancel && !modal.should_close() {
            self.watermark = Some(options);
        }
    }

    fn watermark_preview(&mut self, ui: &mut Ui, options: &WatermarkOptions) {
        let (square, _) = ui.allocate_exact_size(Vec2::splat(PREVIEW), Sense::hover());
        let mut choice = self.pages.items()[options.page].choice.clone();
        choice.watermark = options.watermark().map(Arc::new);
        let (width, height) = self.files.size(choice.origin, choice.quarter_turns);
        let size = vec2(width, height) * (PREVIEW / width.max(height));
        let rect = Rect::from_center_size(square.center(), size);
        self.files.want_full(ui.ctx(), choice.origin, size);
        self.files.paint_full(ui.painter(), choice.origin, choice.quarter_turns, rect);
        let view = self.page_view(options.page, rect);
        self.files.paint_highlights(ui.painter(), choice.origin, view, &choice.marks);
        form::paint(ui.painter(), view, &self.files, &choice);
        self.marking.painter.paint(ui.painter(), view, &choice);
    }
}
