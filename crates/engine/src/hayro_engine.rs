use hayro::hayro_interpret::font::{Glyph as FontGlyph, GlyphRun};
use std::sync::Arc;

use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::{BezPath, Rect as KurboRect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::{Document, Glyph, Note, OpenError, OutlineItem, PageImage, PageSize, PageText, Rect};
use crate::{notes, outline};

pub struct HayroDocument {
    pdf: Pdf,
}

impl HayroDocument {
    pub fn open(data: Arc<Vec<u8>>, password: &str) -> Result<Self, OpenError> {
        match Pdf::new_with_password(data, password) {
            Ok(pdf) if pdf.pages().is_empty() => Err(OpenError::Invalid),
            Ok(pdf) => Ok(Self { pdf }),
            Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
                Err(OpenError::Password)
            }
            Err(LoadPdfError::Decryption(_)) => Err(OpenError::UnsupportedEncryption),
            Err(LoadPdfError::Invalid) => Err(OpenError::Invalid),
        }
    }

    fn page(&self, index: usize) -> &Page<'_> {
        &self.pdf.pages()[index]
    }
}

impl Document for HayroDocument {
    fn page_sizes(&self) -> Vec<PageSize> {
        self.pdf
            .pages()
            .iter()
            .map(|page| {
                let (width, height) = page.render_dimensions();
                PageSize { width, height }
            })
            .collect()
    }

    fn render(&self, page: usize, scale: f32, max_side: usize) -> PageImage {
        let page = self.page(page);
        let (width, height) = page.render_dimensions();
        // hayro stores image sides as u16 and rounds them down, so tiny pages need a floor.
        let max_side = max_side.min(usize::from(u16::MAX)) as f32;
        let scale = scale.min(max_side / width.max(height));
        let pixmap = hayro::render(
            page,
            // The cache can't be cleared and would grow with every page, so each render has its own.
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale.max(1.0 / width),
                y_scale: scale.max(1.0 / height),
                bg_color: WHITE,
            },
        );
        PageImage {
            width: pixmap.width().into(),
            height: pixmap.height().into(),
            rgba: pixmap.data_as_u8_slice().to_vec(),
        }
    }

    fn text(&self, page: usize) -> PageText {
        let page = self.page(page);
        let (width, height) = page.render_dimensions();
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            KurboRect::new(0.0, 0.0, width.into(), height.into()),
            &InterpreterCache::new(),
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut collector = GlyphCollector::default();
        interpret_page(page, &mut context, &mut collector);
        PageText::new(collector.glyphs)
    }

    fn notes(&self, page: usize) -> Vec<Note> {
        notes::read(self.page(page))
    }

    fn outline(&self) -> Vec<OutlineItem> {
        outline::read(&self.pdf)
    }
}

/// Ignores everything on a page except its glyphs.
#[derive(Default)]
struct GlyphCollector {
    glyphs: Vec<Glyph>,
}

impl<'a> Device<'a> for GlyphCollector {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        // Glyph space has 1000 units per em. These are typical limits of a line of text.
        const ASCENT: f64 = 800.0;
        const DESCENT: f64 = -200.0;
        const DEFAULT_ADVANCE: f32 = 500.0;

        for glyph in run.glyphs() {
            let (unicode, advance) = match &**glyph {
                FontGlyph::Outline(glyph) => (glyph.as_unicode(), glyph.advance_width()),
                FontGlyph::Type3(glyph) => (glyph.as_unicode(), glyph.advance_width()),
            };
            let text = match unicode {
                Some(BfString::Char(char)) => char.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let advance = f64::from(advance.unwrap_or(DEFAULT_ADVANCE));
            let bounds = (props.transform * glyph.transform())
                .transform_rect_bbox(KurboRect::new(0.0, DESCENT, advance, ASCENT));
            self.glyphs.push(Glyph {
                text,
                rect: Rect {
                    left: bounds.x0 as f32,
                    top: bounds.y0 as f32,
                    right: bounds.x1 as f32,
                    bottom: bounds.y1 as f32,
                },
            });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
