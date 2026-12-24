//! Project files: the original PDFs and what the user made out of them, to go on editing later.
//!
//! A project is a ZIP file without compression, because PDFs are already compressed. It has the
//! PDFs and the images as they were, and `project.json`, which lists them and the pages of the final
//! document, with what the user put on top of them.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use assembler::{
    Area, Color, Content, FieldId, FieldValue, Filled, Ink, Mark, PageChoice, PageOrigin, Picture,
    Stamp, Watermark,
};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "fpdfproj";
const MANIFEST: &str = "project.json";
/// Goes up when older versions of the app could not read new projects correctly.
const FORMAT: u32 = 4;
/// Older versions can read projects without highlights and forms that are filled in.
const FORMAT_WITH_WATERMARKS: u32 = 3;
/// Even older ones, those without blank pages and watermarks.
const FORMAT_WITH_MARKS: u32 = 2;
/// The first ones, those without marks.
const FIRST_FORMAT: u32 = 1;

pub struct Project {
    pub sources: Vec<ProjectSource>,
    /// The final document. The sources are indexes in the list above.
    pub pages: Vec<PageChoice>,
}

pub struct ProjectSource {
    pub name: String,
    /// The PDF as it was, still protected if it has a password.
    pub data: Arc<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProjectError {
    Damaged,
    /// Made by a later version of the app.
    TooNew,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: u32,
    sources: Vec<ManifestSource>,
    pages: Vec<ManifestPage>,
}

#[derive(Serialize, Deserialize)]
struct ManifestSource {
    name: String,
    /// The PDF inside the project.
    file: String,
    /// What the user wrote in its form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<ManifestField>,
}

#[derive(Serialize, Deserialize)]
struct ManifestField {
    /// The number and the generation of the field in the PDF.
    id: FieldId,
    #[serde(flatten)]
    value: ManifestValue,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ManifestValue {
    Text(String),
    State(String),
}

#[derive(Serialize, Deserialize)]
struct ManifestPage {
    #[serde(default)]
    source: usize,
    /// Starts at 0.
    #[serde(default)]
    page: usize,
    /// The width and height of a blank page, which has no source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blank: Option<[u32; 2]>,
    /// Clockwise.
    quarter_turns: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<ManifestMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    watermark: Option<ManifestWatermark>,
}

#[derive(Serialize, Deserialize)]
struct ManifestWatermark {
    width: f32,
    angle: f32,
    opacity: f32,
    #[serde(flatten)]
    stamp: ManifestStamp,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ManifestStamp {
    Text { text: String, color: Color },
    Image { file: String },
}

#[derive(Serialize, Deserialize)]
struct ManifestMark {
    x: f32,
    y: f32,
    #[serde(default)]
    quarter_turns: u8,
    #[serde(flatten)]
    content: ManifestContent,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ManifestContent {
    Text {
        text: String,
        size: f32,
        color: Color,
    },
    Note {
        text: String,
    },
    Image {
        /// The image inside the project.
        file: String,
        width: f32,
    },
    Drawing {
        width: f32,
        height: f32,
        thickness: f32,
        color: Color,
        strokes: Vec<Vec<[f32; 2]>>,
    },
    Highlight {
        color: Color,
        areas: Vec<Area>,
    },
}

impl Project {
    pub fn read(data: &[u8]) -> Result<Self, ProjectError> {
        let mut archive = ZipArchive::new(Cursor::new(data)).map_err(|_| ProjectError::Damaged)?;
        let manifest = read_entry(&mut archive, MANIFEST)?;
        // Look at the format alone first, because the rest may have changed.
        let value: serde_json::Value =
            serde_json::from_slice(&manifest).map_err(|_| ProjectError::Damaged)?;
        if value["format"].as_u64().is_some_and(|format| format > u64::from(FORMAT)) {
            return Err(ProjectError::TooNew);
        }
        let manifest: Manifest =
            serde_json::from_value(value).map_err(|_| ProjectError::Damaged)?;

        let mut filled = Vec::new();
        let sources = manifest
            .sources
            .into_iter()
            .map(|source| {
                let data = Arc::new(read_entry(&mut archive, &source.file)?);
                let values = source.fields.into_iter().map(|field| match field.value {
                    ManifestValue::Text(text) => (field.id, FieldValue::Text(text)),
                    ManifestValue::State(state) => (field.id, FieldValue::State(state)),
                });
                filled.push(Arc::new(values.collect::<Filled>()));
                Ok(ProjectSource { name: source.name, data })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut pictures = HashMap::new();
        let pages = manifest.pages.into_iter().map(|page| {
            let marks =
                page.marks.into_iter().map(|mark| read_mark(mark, &mut archive, &mut pictures));
            let marks = marks.collect::<Result<_, _>>()?;
            let watermark = page
                .watermark
                .map(|watermark| read_watermark(watermark, &mut archive, &mut pictures));
            Ok(PageChoice {
                origin: match page.blank {
                    Some([width, height]) => {
                        PageOrigin::Blank { width: width.max(1), height: height.max(1) }
                    }
                    None => PageOrigin::Source { source: page.source, page: page.page },
                },
                quarter_turns: page.quarter_turns % 4,
                watermark: watermark.transpose()?,
                marks: Arc::new(marks),
                filled: match page.blank {
                    Some(_) => Arc::default(),
                    None => filled.get(page.source).cloned().unwrap_or_default(),
                },
            })
        });
        let pages = pages.collect::<Result<_, _>>()?;
        Ok(Self { sources, pages })
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let file = |index: usize| format!("sources/{}.pdf", index + 1);
        let sources = self.sources.iter().enumerate();
        let mut pictures: Vec<&Picture> = Vec::new();
        let is_new = |page: &PageChoice| {
            let mut marks = page.marks.iter();
            !page.filled.is_empty()
                || marks.any(|mark| matches!(mark.content, Content::Highlight { .. }))
        };
        let has_watermark = |page: &PageChoice| {
            page.watermark.is_some() || matches!(page.origin, PageOrigin::Blank { .. })
        };
        let format = if self.pages.iter().any(is_new) {
            FORMAT
        } else if self.pages.iter().any(has_watermark) {
            FORMAT_WITH_WATERMARKS
        } else if self.pages.iter().any(|page| !page.marks.is_empty()) {
            FORMAT_WITH_MARKS
        } else {
            FIRST_FORMAT
        };
        let manifest = Manifest {
            format,
            sources: sources
                .map(|(index, source)| ManifestSource {
                    name: source.name.clone(),
                    file: file(index),
                    fields: write_fields(index, &self.pages),
                })
                .collect(),
            pages: self
                .pages
                .iter()
                .map(|choice| {
                    let (source, page, blank) = match choice.origin {
                        PageOrigin::Source { source, page } => (source, page, None),
                        PageOrigin::Blank { width, height } => (0, 0, Some([width, height])),
                    };
                    let marks = choice.marks.iter().map(|mark| write_mark(mark, &mut pictures));
                    let marks = marks.collect();
                    let watermark = choice.watermark.as_deref();
                    ManifestPage {
                        source,
                        page,
                        blank,
                        quarter_turns: choice.quarter_turns,
                        marks,
                        watermark: watermark.map(|it| write_watermark(it, &mut pictures)),
                    }
                })
                .collect(),
        };
        let manifest = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;

        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, data: &[u8]| {
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .large_file(u32::try_from(data.len()).is_err());
            archive.start_file(name, options).map_err(|error| error.to_string())?;
            archive.write_all(data).map_err(|error| error.to_string())
        };
        add(MANIFEST, &manifest)?;
        for (index, source) in self.sources.iter().enumerate() {
            add(&file(index), &source.data)?;
        }
        for (index, picture) in pictures.iter().enumerate() {
            add(&picture_file(index), picture.file())?;
        }
        Ok(archive.finish().map_err(|error| error.to_string())?.into_inner())
    }
}

fn picture_file(index: usize) -> String {
    format!("images/{}", index + 1)
}

/// Gives the name of an image in the project. The same signature can be on many pages.
fn add_picture<'a>(picture: &'a Picture, pictures: &mut Vec<&'a Picture>) -> String {
    let index = pictures.iter().position(|other| *other == picture).unwrap_or_else(|| {
        pictures.push(picture);
        pictures.len() - 1
    });
    picture_file(index)
}

fn read_picture(
    file: String,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    pictures: &mut HashMap<String, Arc<Picture>>,
) -> Result<Arc<Picture>, ProjectError> {
    if let Some(picture) = pictures.get(&file) {
        return Ok(picture.clone());
    }
    let picture = Picture::read(read_entry(archive, &file)?).ok_or(ProjectError::Damaged)?;
    let picture = Arc::new(picture);
    pictures.insert(file, picture.clone());
    Ok(picture)
}

fn write_watermark<'a>(
    watermark: &'a Watermark,
    pictures: &mut Vec<&'a Picture>,
) -> ManifestWatermark {
    let stamp = match &watermark.stamp {
        Stamp::Text { text, color } => ManifestStamp::Text { text: text.clone(), color: *color },
        Stamp::Image(picture) => ManifestStamp::Image { file: add_picture(picture, pictures) },
    };
    let Watermark { width, angle, opacity, .. } = *watermark;
    ManifestWatermark { width, angle, opacity, stamp }
}

fn read_watermark(
    watermark: ManifestWatermark,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    pictures: &mut HashMap<String, Arc<Picture>>,
) -> Result<Arc<Watermark>, ProjectError> {
    let ManifestWatermark { width, angle, opacity, stamp } = watermark;
    let stamp = match stamp {
        ManifestStamp::Text { text, color } => Stamp::Text { text, color },
        ManifestStamp::Image { file } => Stamp::Image(read_picture(file, archive, pictures)?),
    };
    Ok(Arc::new(Watermark { stamp, width, angle, opacity }))
}

/// What the user wrote in the form of a source. All of its pages have the same.
fn write_fields(source: usize, pages: &[PageChoice]) -> Vec<ManifestField> {
    let is_from = |choice: &&PageChoice| matches!(choice.origin, PageOrigin::Source { source: it, .. } if it == source);
    let filled = pages.iter().find(is_from).map(|choice| choice.filled.iter());
    let field = |(&id, value): (&FieldId, &FieldValue)| {
        let value = match value.clone() {
            FieldValue::Text(text) => ManifestValue::Text(text),
            FieldValue::State(state) => ManifestValue::State(state),
        };
        ManifestField { id, value }
    };
    filled.into_iter().flatten().map(field).collect()
}

fn write_mark<'a>(mark: &'a Mark, pictures: &mut Vec<&'a Picture>) -> ManifestMark {
    let content = match &mark.content {
        Content::Text { text, size, color } => {
            ManifestContent::Text { text: text.clone(), size: *size, color: *color }
        }
        Content::Note(text) => ManifestContent::Note { text: text.clone() },
        Content::Image { picture, width } => {
            ManifestContent::Image { file: add_picture(picture, pictures), width: *width }
        }
        Content::Drawing { ink, width, color } => ManifestContent::Drawing {
            width: *width,
            height: ink.height,
            thickness: ink.thickness,
            color: *color,
            strokes: ink.strokes.clone(),
        },
        Content::Highlight { areas, color } => {
            ManifestContent::Highlight { color: *color, areas: areas.to_vec() }
        }
    };
    ManifestMark { x: mark.x, y: mark.y, quarter_turns: mark.quarter_turns, content }
}

fn read_mark(
    mark: ManifestMark,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    pictures: &mut HashMap<String, Arc<Picture>>,
) -> Result<Mark, ProjectError> {
    let content = match mark.content {
        ManifestContent::Text { text, size, color } => Content::Text { text, size, color },
        ManifestContent::Note { text } => Content::Note(text),
        ManifestContent::Image { file, width } => {
            Content::Image { picture: read_picture(file, archive, pictures)?, width }
        }
        ManifestContent::Drawing { width, height, thickness, color, strokes } => {
            Content::Drawing { ink: Arc::new(Ink { height, thickness, strokes }), width, color }
        }
        ManifestContent::Highlight { color, areas } => {
            Content::Highlight { areas: Arc::new(areas), color }
        }
    };
    Ok(Mark { x: mark.x, y: mark.y, quarter_turns: mark.quarter_turns % 4, content })
}

fn read_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Vec<u8>, ProjectError> {
    let mut entry = archive.by_name(name).map_err(|_| ProjectError::Damaged)?;
    let mut data = Vec::new();
    // This also checks that the entry is as it was written.
    entry.read_to_end(&mut data).map_err(|_| ProjectError::Damaged)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let source = |name: &str, data: &[u8]| ProjectSource {
            name: name.to_owned(),
            data: Arc::new(data.to_vec()),
        };
        Project {
            sources: vec![source("a.pdf", b"first"), source("a.pdf", b"second, protected")],
            pages: vec![
                PageChoice { quarter_turns: 3, ..PageOrigin::Source { source: 1, page: 4 }.into() },
                PageOrigin::Source { source: 0, page: 0 }.into(),
            ],
        }
    }

    #[test]
    fn reads_what_it_wrote() {
        let read = Project::read(&project().write().unwrap()).ok().unwrap();
        assert_eq!(read.pages, project().pages);
        for (read, written) in read.sources.iter().zip(project().sources) {
            assert_eq!((&read.name, &read.data), (&written.name, &written.data));
        }
        assert_eq!(read.sources.len(), 2);
    }

    #[test]
    fn keeps_what_is_on_top_of_the_pages() {
        let icon = include_bytes!("../tests/samples/signature.png");
        let picture = Arc::new(Picture::read(icon.to_vec()).unwrap());
        let ink = Ink::new(vec![vec![[0.0, 3.0], [10.5, 7.0]], vec![[4.0, 4.0]]], 1.5).unwrap().0;
        let contents = [
            Content::Text { text: "Año\n«2»".to_owned(), size: 12.5, color: [1, 2, 3] },
            Content::Note("A note".to_owned()),
            Content::Image { picture: picture.clone(), width: 80.0 },
            Content::Image { picture: picture.clone(), width: 40.0 },
            Content::Drawing { ink: Arc::new(ink), width: 33.3, color: [0, 0, 255] },
            Content::Highlight {
                areas: Arc::new(vec![[0.0, 0.5, 30.0, 12.0]]),
                color: [255, 230, 0],
            },
        ];
        let marks = contents.map(|content| Mark { x: 1.25, y: 700.1, quarter_turns: 1, content });
        let mut project = project();
        project.pages[1].marks = Arc::new(marks.to_vec());
        project.pages.push(PageOrigin::Blank { width: 595, height: 842 }.into());
        let watermark = |stamp| Watermark { stamp, width: 0.8, angle: 45.0, opacity: 0.25 };
        let text = Stamp::Text { text: "Borrador".to_owned(), color: [9, 8, 7] };
        project.pages[2].watermark = Some(Arc::new(watermark(text)));
        project.pages[0].watermark = Some(Arc::new(watermark(Stamp::Image(picture))));
        let values = [
            ((12, 0), FieldValue::Text("Año".to_owned())),
            ((3, 1), FieldValue::State("Yes".to_owned())),
        ];
        project.pages[0].filled = Arc::new(Filled::from(values));
        let data = project.write().unwrap();
        assert!(Project::read(&data).ok().unwrap().pages == project.pages);
        // The image is there once.
        assert_eq!(data.windows(icon.len()).filter(|bytes| bytes == icon).count(), 1);
    }

    #[test]
    fn rejects_damaged_and_later_projects() {
        let data = project().write().unwrap();
        assert_eq!(Project::read(b"").err(), Some(ProjectError::Damaged));
        assert_eq!(Project::read(&data[..data.len() / 2]).err(), Some(ProjectError::Damaged));

        let change = |from: &[u8], to: &[u8]| {
            let start = data.windows(from.len()).position(|bytes| bytes == from).unwrap();
            let mut data = data.clone();
            data[start..start + to.len()].copy_from_slice(to);
            data
        };
        assert_eq!(Project::read(&change(b"first", b"fir5t")).err(), Some(ProjectError::Damaged));

        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        archive.start_file(MANIFEST, options).unwrap();
        archive.write_all(br#"{"format": 5, "layers": []}"#).unwrap();
        let later = archive.finish().unwrap().into_inner();
        assert_eq!(Project::read(&later).err(), Some(ProjectError::TooNew));
    }
}
