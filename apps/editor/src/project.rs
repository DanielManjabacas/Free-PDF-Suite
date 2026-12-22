//! Project files: the original PDFs and what the user made out of them, to go on editing later.
//!
//! A project is a ZIP file without compression, because PDFs are already compressed. It has the
//! PDFs and the images as they were, and `project.json`, which lists them and the pages of the final
//! document, with what the user put on top of them.

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use assembler::{Color, Content, Ink, Mark, PageChoice, Picture};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "fpdfproj";
const MANIFEST: &str = "project.json";
/// Goes up when older versions of the app could not read new projects correctly.
const FORMAT: u32 = 2;
/// Older versions can read projects without marks.
const FORMAT_WITHOUT_MARKS: u32 = 1;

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
}

#[derive(Serialize, Deserialize)]
struct ManifestPage {
    source: usize,
    /// Starts at 0.
    page: usize,
    /// Clockwise.
    quarter_turns: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<ManifestMark>,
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

        let sources = manifest
            .sources
            .into_iter()
            .map(|source| {
                let data = Arc::new(read_entry(&mut archive, &source.file)?);
                Ok(ProjectSource { name: source.name, data })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut pictures = HashMap::new();
        let pages = manifest.pages.into_iter().map(|page| {
            let marks =
                page.marks.into_iter().map(|mark| read_mark(mark, &mut archive, &mut pictures));
            Ok(PageChoice {
                source: page.source,
                page: page.page,
                quarter_turns: page.quarter_turns % 4,
                marks: Arc::new(marks.collect::<Result<_, _>>()?),
            })
        });
        let pages = pages.collect::<Result<_, _>>()?;
        Ok(Self { sources, pages })
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let file = |index: usize| format!("sources/{}.pdf", index + 1);
        let sources = self.sources.iter().enumerate();
        let mut pictures: Vec<&Picture> = Vec::new();
        let has_marks = self.pages.iter().any(|page| !page.marks.is_empty());
        let manifest = Manifest {
            format: if has_marks { FORMAT } else { FORMAT_WITHOUT_MARKS },
            sources: sources
                .map(|(index, source)| ManifestSource {
                    name: source.name.clone(),
                    file: file(index),
                })
                .collect(),
            pages: self
                .pages
                .iter()
                .map(|choice| ManifestPage {
                    source: choice.source,
                    page: choice.page,
                    quarter_turns: choice.quarter_turns,
                    marks: choice
                        .marks
                        .iter()
                        .map(|mark| write_mark(mark, &mut pictures))
                        .collect(),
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

fn write_mark<'a>(mark: &'a Mark, pictures: &mut Vec<&'a Picture>) -> ManifestMark {
    let content = match &mark.content {
        Content::Text { text, size, color } => {
            ManifestContent::Text { text: text.clone(), size: *size, color: *color }
        }
        Content::Note(text) => ManifestContent::Note { text: text.clone() },
        Content::Image { picture, width } => {
            // The same signature can be on many pages.
            let index =
                pictures.iter().position(|other| *other == &**picture).unwrap_or_else(|| {
                    pictures.push(picture);
                    pictures.len() - 1
                });
            ManifestContent::Image { file: picture_file(index), width: *width }
        }
        Content::Drawing { ink, width, color } => ManifestContent::Drawing {
            width: *width,
            height: ink.height,
            thickness: ink.thickness,
            color: *color,
            strokes: ink.strokes.clone(),
        },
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
            let picture = match pictures.get(&file) {
                Some(picture) => picture.clone(),
                None => {
                    let picture = Picture::read(read_entry(archive, &file)?);
                    let picture = Arc::new(picture.ok_or(ProjectError::Damaged)?);
                    pictures.insert(file, picture.clone());
                    picture
                }
            };
            Content::Image { picture, width }
        }
        ManifestContent::Drawing { width, height, thickness, color, strokes } => {
            Content::Drawing { ink: Arc::new(Ink { height, thickness, strokes }), width, color }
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
                PageChoice { source: 1, page: 4, quarter_turns: 3, marks: Arc::default() },
                PageChoice { source: 0, page: 0, quarter_turns: 0, marks: Arc::default() },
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
            Content::Image { picture, width: 40.0 },
            Content::Drawing { ink: Arc::new(ink), width: 33.3, color: [0, 0, 255] },
        ];
        let marks = contents.map(|content| Mark { x: 1.25, y: 700.1, quarter_turns: 1, content });
        let mut project = project();
        project.pages[1].marks = Arc::new(marks.to_vec());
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
        archive.write_all(br#"{"format": 3, "layers": []}"#).unwrap();
        let later = archive.finish().unwrap().into_inner();
        assert_eq!(Project::read(&later).err(), Some(ProjectError::TooNew));
    }
}
