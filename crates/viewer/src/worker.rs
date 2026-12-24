//! Reads, draws and searches the document on a thread of its own, so that the window never waits.

use std::collections::VecDeque;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use engine::{Document, Note, OpenError, OutlineItem, PageImage, PageSize, PageText, Rect};
use language::{fill, texts};

pub enum Command {
    Open {
        path: PathBuf,
        password: String,
    },
    /// Draw these pages, in this order. Replaces the previous list.
    Draw {
        pages: Vec<usize>,
        scale: f32,
        max_side: usize,
    },
    /// Look for some text in every page. Replaces the previous search.
    Search {
        id: u64,
        query: String,
    },
    /// Get the text between two places.
    Copy {
        start: TextPosition,
        end: TextPosition,
    },
}

/// What it takes to open the document again.
#[derive(Clone)]
pub struct OpenedFile {
    pub data: Arc<Vec<u8>>,
    pub password: String,
}

/// A place between two glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPosition {
    pub page: usize,
    /// The index of the glyph after the place, at most the number of glyphs on the page.
    pub glyph: usize,
}

pub enum Event {
    Opened {
        path: PathBuf,
        file: OpenedFile,
        sizes: Vec<PageSize>,
    },
    /// The outline of the document that was opened. Sent once.
    Outline(Vec<OutlineItem>),
    PasswordNeeded {
        path: PathBuf,
        wrong: bool,
    },
    OpenFailed(String),
    /// `image` is missing if the page could not be drawn.
    Drawn {
        page: usize,
        scale: f32,
        image: Option<PageImage>,
    },
    /// The text and the notes of a page that was drawn or searched. Sent once for each page.
    Text {
        page: usize,
        text: Arc<PageText>,
        notes: Vec<Note>,
    },
    Copied(String),
    /// The matches of one page. Pages are reported in order, also those without matches.
    Searched {
        id: u64,
        page: usize,
        matches: Vec<Vec<Rect>>,
    },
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
        .name("document".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || run(&commands, emit))
        .expect("the system can start a thread");
    (command_sender, event_receiver)
}

fn run(commands: &Receiver<Command>, emit: impl Fn(Event)) {
    let mut open: Option<OpenDocument> = None;
    loop {
        // Take every waiting command before the next piece of work, so that outdated work is
        // dropped. Block only when there is nothing to do.
        let idle = open.as_ref().is_none_or(OpenDocument::is_idle);
        let command = if idle {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        } else {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        };

        match (command, &mut open) {
            (Some(Command::Open { path, password }), _) => match load(path, &password) {
                Ok((document, event)) => {
                    open = Some(document);
                    emit(event);
                }
                Err(event) => emit(event),
            },
            (Some(Command::Draw { pages, scale, max_side }), Some(open)) => {
                open.to_draw = pages.into();
                open.scale = scale;
                open.max_side = max_side;
            }
            (Some(Command::Search { id, query }), Some(open)) => {
                open.search = Some(Search { id, query, next_page: 0 });
            }
            (Some(Command::Copy { start, end }), Some(open)) => {
                let text = open.copy(start, end, &emit);
                emit(Event::Copied(text));
            }
            (None, Some(open)) => open.work(&emit),
            (_, None) => {}
        }
    }
}

fn load(path: PathBuf, password: &str) -> Result<(OpenDocument, Event), Event> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let data = std::fs::read(&path).map_err(|error| {
        Event::OpenFailed(fill(&texts().cannot_read, &[("name", &name), ("error", &error)]))
    })?;
    let data = Arc::new(data);
    // The engine reads untrusted files. A bug in it must not take the app down.
    let opened = catch_unwind(|| {
        engine::open(data.clone(), password).map(|document| {
            let sizes = document.page_sizes();
            (document, sizes)
        })
    });
    match opened.unwrap_or(Err(OpenError::Invalid)) {
        Ok((document, sizes)) => {
            let open = OpenDocument {
                document,
                texts: sizes.iter().map(|_| None).collect(),
                to_draw: VecDeque::new(),
                to_read: VecDeque::new(),
                outline_sent: false,
                scale: 1.0,
                max_side: 0,
                search: None,
            };
            let file = OpenedFile { data, password: password.to_owned() };
            Ok((open, Event::Opened { path, file, sizes }))
        }
        Err(OpenError::Password) => {
            Err(Event::PasswordNeeded { wrong: !password.is_empty(), path })
        }
        Err(OpenError::UnsupportedEncryption) => {
            Err(Event::OpenFailed(fill(&texts().unsupported_encryption, &[("name", &name)])))
        }
        Err(OpenError::Invalid) => {
            Err(Event::OpenFailed(fill(&texts().invalid_pdf, &[("name", &name)])))
        }
    }
}

struct OpenDocument {
    document: Box<dyn Document>,
    /// The text of the pages that have been read.
    texts: Vec<Option<Arc<PageText>>>,
    to_draw: VecDeque<usize>,
    /// Drawn pages whose text comes next.
    to_read: VecDeque<usize>,
    outline_sent: bool,
    scale: f32,
    max_side: usize,
    search: Option<Search>,
}

struct Search {
    id: u64,
    query: String,
    next_page: usize,
}

impl OpenDocument {
    fn is_idle(&self) -> bool {
        self.outline_sent
            && self.to_draw.is_empty()
            && self.to_read.is_empty()
            && self.search.is_none()
    }

    /// Draws one page or, if none is waiting, reads or searches one.
    fn work(&mut self, emit: impl Fn(Event)) {
        if let Some(page) = self.to_draw.pop_front() {
            let scale = self.scale;
            let draw = || self.document.render(page, scale, self.max_side);
            let image = catch_unwind(AssertUnwindSafe(draw)).ok();
            emit(Event::Drawn { page, scale, image });
            if self.texts[page].is_none() {
                self.to_read.push_back(page);
            }
        } else if !self.outline_sent {
            self.outline_sent = true;
            let outline = catch_unwind(AssertUnwindSafe(|| self.document.outline()));
            emit(Event::Outline(outline.unwrap_or_default()));
        } else if let Some(page) = self.to_read.pop_front() {
            self.text(page, emit);
        } else if let Some(search) = &self.search {
            let (id, page) = (search.id, search.next_page);
            let text = self.text(page, &emit);
            let search = self.search.as_mut().expect("it was there");
            let matches = text.find(&search.query);
            emit(Event::Searched { id, page, matches });
            search.next_page += 1;
            if search.next_page == self.texts.len() {
                self.search = None;
            }
        }
    }

    /// The text of a page, read only once.
    fn text(&mut self, page: usize, emit: impl Fn(Event)) -> Arc<PageText> {
        if let Some(text) = &self.texts[page] {
            return text.clone();
        }
        let text = catch_unwind(AssertUnwindSafe(|| self.document.text(page)))
            .unwrap_or_else(|_| PageText::new(Vec::new()));
        let text = Arc::new(text);
        self.texts[page] = Some(text.clone());
        let notes = catch_unwind(AssertUnwindSafe(|| self.document.notes(page)));
        emit(Event::Text { page, text: text.clone(), notes: notes.unwrap_or_default() });
        text
    }

    fn copy(&mut self, start: TextPosition, end: TextPosition, emit: impl Fn(Event)) -> String {
        let pages: Vec<String> = (start.page..=end.page)
            .map(|page| {
                let text = self.text(page, &emit);
                text.text(glyphs_between(start, end, page, text.glyph_count()))
            })
            .collect();
        pages.join("\n")
    }
}

/// The glyphs of one page that are between two places.
pub fn glyphs_between(
    start: TextPosition,
    end: TextPosition,
    page: usize,
    glyph_count: usize,
) -> Range<usize> {
    if page < start.page || page > end.page {
        return 0..0;
    }
    let first = if page == start.page { start.glyph } else { 0 };
    let last = if page == end.page { end.glyph.min(glyph_count) } else { glyph_count };
    first.min(last)..last
}
