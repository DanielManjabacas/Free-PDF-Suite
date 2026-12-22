//! Project files: the original PDFs and what the user made out of them, to go on editing later.
//!
//! A project is a ZIP file without compression, because PDFs are already compressed. It has the
//! PDFs as they were and `project.json`, which lists them and the pages of the final document.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use assembler::PageChoice;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "fpdfproj";
const MANIFEST: &str = "project.json";
/// Goes up when older versions of the app could not read new projects correctly.
const FORMAT: u32 = 1;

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
        let pages = manifest.pages.into_iter().map(|page| PageChoice {
            source: page.source,
            page: page.page,
            quarter_turns: page.quarter_turns % 4,
        });
        Ok(Self { sources, pages: pages.collect() })
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let file = |index: usize| format!("sources/{}.pdf", index + 1);
        let sources = self.sources.iter().enumerate();
        let manifest = Manifest {
            format: FORMAT,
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
        Ok(archive.finish().map_err(|error| error.to_string())?.into_inner())
    }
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
                PageChoice { source: 1, page: 4, quarter_turns: 3 },
                PageChoice { source: 0, page: 0, quarter_turns: 0 },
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
        archive.write_all(br#"{"format": 2, "layers": []}"#).unwrap();
        let later = archive.finish().unwrap().into_inner();
        assert_eq!(Project::read(&later).err(), Some(ProjectError::TooNew));
    }
}
