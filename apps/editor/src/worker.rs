//! Reads, draws and writes files on a thread of its own, so that the window never waits.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use assembler::{Field, PageChoice, PageOrigin, Quality, Source, assemble, assemble_smaller};
use engine::{Document, OpenError, PageImage, PageSize, PageText};
use language::{fill, texts};

use crate::files::PageId;
use crate::project::{Project, ProjectError, ProjectSource};
use crate::smaller::describe_size;

/// The longer side of a thumbnail in points of the screen.
pub const THUMBNAIL_SIDE: f32 = 180.0;

/// Why files are read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// Start again with one PDF.
    Open,
    /// Go on with a saved project.
    Project,
    /// Add a PDF to the sources.
    Attach,
}

/// What the user can change: the sources, and the pages of the final document.
#[derive(Clone, Default, PartialEq)]
pub struct Work {
    pub sources: Vec<usize>,
    pub pages: Vec<PageChoice>,
}

/// A picture of a page.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Drawing {
    pub page: PageId,
    /// The longer side, in pixels.
    pub side: u32,
    /// Whether it is for reading, and not a thumbnail.
    pub full: bool,
}

pub enum Command {
    Load {
        load: Load,
        path: PathBuf,
        /// Those that the user has given so far. A project can need several.
        passwords: Vec<String>,
    },
    /// Forget these sources.
    Detach(Vec<usize>),
    /// Draw these pages. Replaces the previous list.
    Draw(Vec<Drawing>),
    /// Read the text of a page.
    ReadText(PageId),
    /// Write a project.
    SaveProject { path: PathBuf, work: Work },
    /// Write one PDF.
    Export {
        path: PathBuf,
        pages: Vec<PageChoice>,
        /// How good the photos have to be, if the file has to be smaller.
        quality: Option<Quality>,
        /// The work, if these are all of its pages.
        work: Option<Work>,
    },
    /// Write one PDF per page.
    Split { folder: PathBuf, pages: Vec<PageChoice> },
    /// Make one PDF to print, without a file.
    Print(Vec<PageChoice>),
}

pub enum Event {
    Loaded {
        load: Load,
        path: PathBuf,
        sources: Vec<LoadedSource>,
        /// The final document that they come with.
        pages: Vec<PageChoice>,
    },
    PasswordNeeded {
        load: Load,
        path: PathBuf,
        passwords: Vec<String>,
        /// The protected PDF.
        name: String,
        wrong: bool,
    },
    /// `image` is missing if the page could not be drawn.
    Drawn {
        drawing: Drawing,
        image: Option<PageImage>,
    },
    TextRead {
        page: PageId,
        text: PageText,
    },
    ProjectSaved {
        path: PathBuf,
        work: Work,
    },
    Exported {
        text: String,
        work: Option<Work>,
    },
    /// The PDF to print, or why there is none.
    ToPrint(Result<Vec<u8>, String>),
    Failed(String),
}

pub struct LoadedSource {
    /// Numbers are never used again, so pages of forgotten sources can't be mistaken.
    pub number: usize,
    pub name: String,
    pub sizes: Vec<PageSize>,
    /// The fields of each page that can be filled in.
    pub fields: Arc<Vec<Vec<Field>>>,
}

/// Starts the thread. It calls `notify` after each event and ends when the sender is dropped.
pub fn start(notify: impl Fn() + Send + 'static) -> (Sender<Command>, Receiver<Event>) {
    // Deeply nested documents recurse a lot while they are drawn.
    const STACK_SIZE: usize = 32 * 1024 * 1024;

    let (command_sender, commands) = mpsc::channel();
    let (events, event_receiver) = mpsc::channel();
    let emit = move |event| {
        // The receiver is only gone while the app closes.
        let _ = events.send(event);
        notify();
    };
    thread::Builder::new()
        .name("files".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || run(&commands, emit))
        .expect("the system can start a thread");
    (command_sender, event_receiver)
}

/// A source document.
struct OpenFile {
    name: String,
    /// Missing for those that come inside a project.
    path: Option<PathBuf>,
    /// The PDF as it was, for projects.
    data: Arc<Vec<u8>>,
    /// Draws the pages.
    document: Box<dyn Document>,
    sizes: Vec<PageSize>,
    fields: Arc<Vec<Vec<Field>>>,
    /// Gives the pages to new files.
    source: Source,
}

type Files = BTreeMap<usize, OpenFile>;

fn run(commands: &Receiver<Command>, emit: impl Fn(Event)) {
    let mut files = Files::new();
    let mut next_number = 0;
    let mut to_draw: VecDeque<Drawing> = VecDeque::new();
    loop {
        // Commands come before thumbnails. Block only when there is nothing to draw.
        let command = if to_draw.is_empty() {
            commands.recv().map_err(|_| mpsc::TryRecvError::Disconnected)
        } else {
            commands.try_recv()
        };
        match command {
            Ok(Command::Load { load, path, passwords }) => match read(load, &path, &passwords) {
                Ok((opened, mut pages)) => {
                    for choice in &mut pages {
                        if let PageOrigin::Source { source, .. } = &mut choice.origin {
                            *source += next_number;
                        }
                    }
                    let mut sources = Vec::new();
                    for file in opened {
                        let (name, sizes) = (file.name.clone(), file.sizes.clone());
                        let fields = file.fields.clone();
                        sources.push(LoadedSource { number: next_number, name, sizes, fields });
                        files.insert(next_number, file);
                        next_number += 1;
                    }
                    emit(Event::Loaded { load, path, sources, pages });
                }
                Err(ReadError::Password { name, wrong }) => {
                    emit(Event::PasswordNeeded { load, path, passwords, name, wrong });
                }
                Err(ReadError::Failed(text)) => emit(Event::Failed(text)),
            },
            Ok(Command::Detach(sources)) => {
                files.retain(|number, _| !sources.contains(number));
            }
            Ok(Command::Draw(drawings)) => to_draw = drawings.into(),
            Ok(Command::ReadText(page)) => {
                emit(Event::TextRead { page, text: read_text(&files, page) });
            }
            Ok(Command::SaveProject { path, work }) => emit(save_project(&files, path, work)),
            Ok(Command::Export { path, pages, quality, work }) => {
                emit(export(&files, &path, &pages, quality, work));
            }
            Ok(Command::Split { folder, pages }) => emit(split(&files, &folder, &pages)),
            Ok(Command::Print(pages)) => emit(Event::ToPrint(make(&files, &pages))),
            Err(mpsc::TryRecvError::Empty) => {
                if let Some(drawing) = to_draw.pop_front()
                    && let PageOrigin::Source { source, page } = drawing.page
                    && let Some(file) = files.get(&source)
                {
                    let image = draw(file, page, drawing.side);
                    emit(Event::Drawn { drawing, image });
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => return,
        }
    }
}

enum ReadError {
    Password { name: String, wrong: bool },
    Failed(String),
}

/// Reads a PDF or a project, and gives its sources and the final document that they come with.
fn read(
    load: Load,
    path: &Path,
    passwords: &[String],
) -> Result<(Vec<OpenFile>, Vec<PageChoice>), ReadError> {
    let name = file_name(path);
    let data = fs::read(path).map_err(|error| {
        ReadError::Failed(fill(&texts().cannot_read, &[("name", &name), ("error", &error)]))
    })?;
    let mut keys = Keys { passwords, last_was_right: false };
    if load != Load::Project {
        let mut file = read_pdf(name, Arc::new(data), &mut keys)?;
        file.path = Some(path.to_owned());
        let count = if load == Load::Open { file.sizes.len() } else { 0 };
        let choice = |page| PageOrigin::Source { source: 0, page }.into();
        return Ok((vec![file], (0..count).map(choice).collect()));
    }

    let project = Project::read(&data).map_err(|error| {
        ReadError::Failed(match error {
            ProjectError::Damaged => fill(&texts().invalid_project, &[("name", &name)]),
            ProjectError::TooNew => fill(&texts().newer_project, &[("name", &name)]),
        })
    })?;
    let files = project
        .sources
        .into_iter()
        .map(|source| read_pdf(source.name, source.data, &mut keys))
        .collect::<Result<Vec<_>, _>>()?;
    let exists = |choice: &PageChoice| match choice.origin {
        PageOrigin::Source { source, page } => {
            files.get(source).is_some_and(|file| page < file.sizes.len())
        }
        PageOrigin::Blank { .. } => true,
    };
    if !project.pages.iter().all(exists) {
        return Err(ReadError::Failed(fill(&texts().invalid_project, &[("name", &name)])));
    }
    Ok((files, project.pages))
}

/// The passwords to try on protected PDFs.
struct Keys<'a> {
    passwords: &'a [String],
    /// Whether the last password opened something.
    last_was_right: bool,
}

fn read_pdf(name: String, data: Arc<Vec<u8>>, keys: &mut Keys) -> Result<OpenFile, ReadError> {
    let passwords = std::iter::once("").chain(keys.passwords.iter().map(String::as_str));
    for (index, password) in passwords.enumerate() {
        // Both libraries read untrusted files. A bug in them must not take the app down.
        let opened = catch_unwind(|| {
            engine::open(data.clone(), password).map(|document| {
                let sizes = document.page_sizes();
                (document, sizes)
            })
        });
        let (document, sizes) = match opened.unwrap_or(Err(OpenError::Invalid)) {
            Ok(opened) => opened,
            Err(OpenError::Password) => continue,
            Err(OpenError::UnsupportedEncryption) => {
                return Err(ReadError::Failed(fill(
                    &texts().unsupported_encryption,
                    &[("name", &name)],
                )));
            }
            Err(OpenError::Invalid) => {
                return Err(ReadError::Failed(fill(&texts().invalid_pdf, &[("name", &name)])));
            }
        };
        keys.last_was_right |= index > 0 && index == keys.passwords.len();
        // The two libraries repair damaged files in their own ways. If they don't agree on the
        // pages, the user could see one page and save another.
        let read = || {
            Source::read(&data, password).map(|source| {
                let fields = Arc::new(source.fields());
                (source, fields)
            })
        };
        return match catch_unwind(read) {
            Ok(Ok((source, fields))) if source.page_count() == sizes.len() => {
                Ok(OpenFile { name, path: None, data, document, sizes, fields, source })
            }
            _ => Err(ReadError::Failed(fill(&texts().not_editable, &[("name", &name)]))),
        };
    }
    let wrong = !keys.passwords.is_empty() && !keys.last_was_right;
    Err(ReadError::Password { name, wrong })
}

fn draw(file: &OpenFile, page: usize, side: u32) -> Option<PageImage> {
    let size = file.sizes[page];
    let scale = side as f32 / size.width.max(size.height);
    let side = side as usize;
    catch_unwind(AssertUnwindSafe(|| file.document.render(page, scale, side))).ok()
}

/// The text of a page, which is empty if it can't be read.
fn read_text(files: &Files, page: PageId) -> PageText {
    let read = || {
        let PageOrigin::Source { source, page } = page else { return None };
        Some(files.get(&source)?.document.text(page))
    };
    let text = catch_unwind(AssertUnwindSafe(read)).ok().flatten();
    text.unwrap_or_else(|| PageText::new(Vec::new()))
}

fn save_project(files: &Files, path: PathBuf, work: Work) -> Event {
    let failed = |error: String| Event::Failed(cannot_save(&path, error));
    let sources = work.sources.iter().map(|number| ProjectSource {
        name: files[number].name.clone(),
        data: files[number].data.clone(),
    });
    let pages = renumber(&work.pages, work.sources.iter());
    let written = Project { sources: sources.collect(), pages }
        .write()
        .and_then(|data| replace_file(&path, &data));
    match written {
        Ok(()) => Event::ProjectSaved { path, work },
        Err(error) => failed(error),
    }
}

fn export(
    files: &Files,
    path: &Path,
    pages: &[PageChoice],
    quality: Option<Quality>,
    work: Option<Work>,
) -> Event {
    let mut originals = files.values().filter_map(|file| file.path.as_deref());
    if originals.any(|original| is_same_file(original, path)) {
        return Event::Failed(texts().is_original.clone());
    }
    let written = match quality {
        Some(quality) => write_smaller(files, path, pages, quality),
        None => write(files, path, pages)
            .map(|()| fill(&texts().pdf_created, &[("path", &path.display())])),
    };
    match written {
        Ok(text) => Event::Exported { text, work },
        Err(error) => Event::Failed(cannot_save(path, error)),
    }
}

fn split(files: &Files, folder: &Path, pages: &[PageChoice]) -> Event {
    for (index, page) in pages.iter().enumerate() {
        let (name, number) = match page.origin {
            PageOrigin::Source { source, page } => (&files[&source].name, page + 1),
            PageOrigin::Blank { .. } => (&texts().file_document, index + 1),
        };
        let original = Path::new(name);
        // Names inside projects can have anything in them.
        let stem = original.file_stem().unwrap_or_default().to_string_lossy();
        let stem = stem.replace(|letter| r#"/\:*?"<>|"#.contains(letter), "_");
        let number = fill(&texts().file_page, &[("number", &number)]);
        let path = free_path(folder, &format!("{stem} - {number}"));
        if let Err(error) = write(files, &path, std::slice::from_ref(page)) {
            return Event::Failed(fill(
                &texts().split_stopped,
                &[
                    ("count", &index),
                    ("total", &pages.len()),
                    ("name", &file_name(&path)),
                    ("error", &error),
                ],
            ));
        }
    }
    let text = fill(&texts().pdfs_created, &[("count", &pages.len()), ("path", &folder.display())]);
    Event::Exported { text, work: None }
}

/// Changes the numbers of the sources to their places in a list.
fn renumber<'a>(
    pages: &[PageChoice],
    sources: impl Iterator<Item = &'a usize> + Clone,
) -> Vec<PageChoice> {
    let mut pages = pages.to_vec();
    for choice in &mut pages {
        if let PageOrigin::Source { source, .. } = &mut choice.origin {
            let index = sources.clone().position(|number| number == source);
            *source = index.expect("pages come from the sources");
        }
    }
    pages
}

fn write(files: &Files, path: &Path, pages: &[PageChoice]) -> Result<(), String> {
    replace_file(path, &make(files, pages)?)
}

/// Writes a smaller PDF, and tells how much smaller it is.
fn write_smaller(
    files: &Files,
    path: &Path,
    pages: &[PageChoice],
    quality: Quality,
) -> Result<String, String> {
    let normal = make(files, pages)?.len();
    let data = make_with(files, pages, |sources, pages| assemble_smaller(sources, pages, quality))?;
    replace_file(path, &data)?;
    let values: [(&str, &dyn std::fmt::Display); 3] = [
        ("path", &path.display()),
        ("size", &describe_size(data.len())),
        ("before", &describe_size(normal)),
    ];
    Ok(fill(&texts().smaller_created, &values))
}

/// The bytes of a PDF with these pages.
fn make(files: &Files, pages: &[PageChoice]) -> Result<Vec<u8>, String> {
    make_with(files, pages, assemble)
}

fn make_with(
    files: &Files,
    pages: &[PageChoice],
    assemble: impl Fn(&[&Source], &[PageChoice]) -> Result<Vec<u8>, assembler::Error>,
) -> Result<Vec<u8>, String> {
    let sources: Vec<&Source> = files.values().map(|file| &file.source).collect();
    let pages = renumber(pages, files.keys());
    catch_unwind(AssertUnwindSafe(|| assemble(&sources, &pages)))
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| texts().damaged_page.clone())
}

/// Writes next to the final place first, so that a failure never leaves half a file there.
fn replace_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let result = fs::write(&temporary, data).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|error: io::Error| error.to_string())
}

/// A path in the folder that no file has yet.
fn free_path(folder: &Path, stem: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.pdf"));
    let others = (2..).map(|number| folder.join(format!("{stem} ({number}).pdf")));
    std::iter::once(first).chain(others).find(|path| !path.exists()).expect("numbers don't end")
}

fn cannot_save(path: &Path, error: String) -> String {
    fill(&texts().cannot_save, &[("name", &file_name(path)), ("error", &error)])
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
