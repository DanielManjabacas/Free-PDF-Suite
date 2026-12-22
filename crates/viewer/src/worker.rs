//! Reads, draws and searches the document on a thread of its own, so that the window never waits.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use engine::{Document, OpenError, PageImage, PageSize, PageText, Rect};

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
}

pub enum Event {
    Opened {
        path: PathBuf,
        sizes: Vec<PageSize>,
    },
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
            (None, Some(open)) => open.work(&emit),
            (_, None) => {}
        }
    }
}

fn load(path: PathBuf, password: &str) -> Result<(OpenDocument, Event), Event> {
    let data = std::fs::read(&path)
        .map_err(|error| Event::OpenFailed(format!("No se pudo leer el archivo: {error}")))?;
    // The engine reads untrusted files. A bug in it must not take the app down.
    let opened = catch_unwind(|| {
        engine::open(data, password).map(|document| {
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
                scale: 1.0,
                max_side: 0,
                search: None,
            };
            Ok((open, Event::Opened { path, sizes }))
        }
        Err(OpenError::Password) => {
            Err(Event::PasswordNeeded { path, wrong: !password.is_empty() })
        }
        Err(OpenError::UnsupportedEncryption) => Err(Event::OpenFailed(
            "Este PDF usa un tipo de cifrado que todavía no se puede abrir.".to_owned(),
        )),
        Err(OpenError::Invalid) => {
            Err(Event::OpenFailed("El archivo no es un PDF válido o está dañado.".to_owned()))
        }
    }
}

struct OpenDocument {
    document: Box<dyn Document>,
    /// The text of the pages that have been searched.
    texts: Vec<Option<PageText>>,
    to_draw: VecDeque<usize>,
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
        self.to_draw.is_empty() && self.search.is_none()
    }

    /// Draws one page or, if none is waiting, searches one.
    fn work(&mut self, emit: impl Fn(Event)) {
        if let Some(page) = self.to_draw.pop_front() {
            let scale = self.scale;
            let draw = || self.document.render(page, scale, self.max_side);
            let image = catch_unwind(AssertUnwindSafe(draw)).ok();
            emit(Event::Drawn { page, scale, image });
        } else if let Some(search) = &mut self.search {
            let page = search.next_page;
            let text = self.texts[page].get_or_insert_with(|| {
                catch_unwind(AssertUnwindSafe(|| self.document.text(page)))
                    .unwrap_or_else(|_| PageText::new(Vec::new()))
            });
            let matches = text.find(&search.query);
            emit(Event::Searched { id: search.id, page, matches });
            search.next_page += 1;
            if search.next_page == self.texts.len() {
                self.search = None;
            }
        }
    }
}
