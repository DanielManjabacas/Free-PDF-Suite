//! Reads, draws and writes files on a thread of its own, so that the window never waits.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use assembler::{PageChoice, Source, assemble};
use engine::{Document, OpenError, PageImage, PageSize};

/// The longer side of a thumbnail in points of the screen.
pub const THUMBNAIL_SIDE: f32 = 180.0;

pub enum Command {
    Add {
        path: PathBuf,
        password: String,
    },
    /// Draw these pages, given as source and page. Replaces the previous list.
    Draw {
        pages: Vec<(usize, usize)>,
        pixels_per_point: f32,
    },
    /// Write one file.
    Save {
        path: PathBuf,
        pages: Vec<PageChoice>,
    },
    /// Write one file per page.
    Split {
        folder: PathBuf,
        pages: Vec<PageChoice>,
    },
}

pub enum Event {
    /// A file was read. Sources are numbered from 0 in the order of these events.
    Added {
        path: PathBuf,
        sizes: Vec<PageSize>,
    },
    PasswordNeeded {
        path: PathBuf,
        wrong: bool,
    },
    /// `image` is missing if the page could not be drawn.
    Drawn {
        page: (usize, usize),
        image: Option<PageImage>,
    },
    Saved(String),
    Failed(String),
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

/// A file on display.
struct OpenFile {
    path: PathBuf,
    /// Draws the pages.
    document: Box<dyn Document>,
    sizes: Vec<PageSize>,
    /// Gives the pages to new files.
    source: Source,
}

fn run(commands: &Receiver<Command>, emit: impl Fn(Event)) {
    let mut files: Vec<OpenFile> = Vec::new();
    let mut to_draw = VecDeque::new();
    let mut pixels_per_point = 1.0;
    loop {
        // Commands come before thumbnails. Block only when there is nothing to draw.
        let command = if to_draw.is_empty() {
            commands.recv().map_err(|_| mpsc::TryRecvError::Disconnected)
        } else {
            commands.try_recv()
        };
        match command {
            Ok(Command::Add { path, password }) => match read(path, &password) {
                Ok(file) => {
                    let (path, sizes) = (file.path.clone(), file.sizes.clone());
                    files.push(file);
                    emit(Event::Added { path, sizes });
                }
                Err(event) => emit(event),
            },
            Ok(Command::Draw { pages, pixels_per_point: new }) => {
                to_draw = pages.into();
                pixels_per_point = new;
            }
            Ok(Command::Save { path, pages }) => emit(save(&files, &path, &pages)),
            Ok(Command::Split { folder, pages }) => emit(split(&files, &folder, &pages)),
            Err(mpsc::TryRecvError::Empty) => {
                if let Some((file, page)) = to_draw.pop_front() {
                    let image = draw(&files[file], page, pixels_per_point);
                    emit(Event::Drawn { page: (file, page), image });
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => return,
        }
    }
}

fn read(path: PathBuf, password: &str) -> Result<OpenFile, Event> {
    let name = file_name(&path);
    let data = fs::read(&path)
        .map_err(|error| Event::Failed(format!("No se pudo leer «{name}»: {error}")))?;
    // Both libraries read untrusted files. A bug in them must not take the app down.
    let opened = catch_unwind(|| {
        engine::open(data.clone(), password).map(|document| {
            let sizes = document.page_sizes();
            (document, sizes)
        })
    });
    let (document, sizes) = match opened.unwrap_or(Err(OpenError::Invalid)) {
        Ok(opened) => opened,
        Err(OpenError::Password) => {
            return Err(Event::PasswordNeeded { path, wrong: !password.is_empty() });
        }
        Err(OpenError::UnsupportedEncryption) => {
            return Err(Event::Failed(format!(
                "«{name}» usa un tipo de cifrado que todavía no se puede abrir."
            )));
        }
        Err(OpenError::Invalid) => {
            return Err(Event::Failed(format!("«{name}» no es un PDF válido o está dañado.")));
        }
    };
    // The two libraries repair damaged files in their own ways. If they don't agree on the pages,
    // the user could see one page and save another.
    match catch_unwind(|| Source::read(&data, password)) {
        Ok(Ok(source)) if source.page_count() == sizes.len() => {
            Ok(OpenFile { path, document, sizes, source })
        }
        _ => Err(Event::Failed(format!(
            "«{name}» se puede leer, pero está dañado y no se puede editar."
        ))),
    }
}

fn draw(file: &OpenFile, page: usize, pixels_per_point: f32) -> Option<PageImage> {
    let size = file.sizes[page];
    let side = THUMBNAIL_SIDE * pixels_per_point;
    let scale = side / size.width.max(size.height);
    catch_unwind(AssertUnwindSafe(|| file.document.render(page, scale, side as usize))).ok()
}

fn save(files: &[OpenFile], path: &Path, pages: &[PageChoice]) -> Event {
    if files.iter().any(|file| is_same_file(&file.path, path)) {
        return Event::Failed(
            "Elige otro nombre: ese archivo es uno de los originales, y no se modifican."
                .to_owned(),
        );
    }
    match write(files, path, pages) {
        Ok(()) => Event::Saved(format!("Guardado: {}", path.display())),
        Err(error) => Event::Failed(format!("No se pudo guardar «{}»: {error}", file_name(path))),
    }
}

fn split(files: &[OpenFile], folder: &Path, pages: &[PageChoice]) -> Event {
    for (index, page) in pages.iter().enumerate() {
        let original = &files[page.source].path;
        let stem = original.file_stem().unwrap_or_default().to_string_lossy();
        let path = free_path(folder, &format!("{stem} - página {}", page.page + 1));
        if let Err(error) = write(files, &path, &[*page]) {
            return Event::Failed(format!(
                "Se guardaron {index} de {} archivos. Falló «{}»: {error}",
                pages.len(),
                file_name(&path)
            ));
        }
    }
    Event::Saved(format!("Guardados {} archivos en {}", pages.len(), folder.display()))
}

/// Writes next to the final place first, so that a failure never leaves half a file there.
fn write(files: &[OpenFile], path: &Path, pages: &[PageChoice]) -> Result<(), String> {
    let sources: Vec<&Source> = files.iter().map(|file| &file.source).collect();
    let data = catch_unwind(AssertUnwindSafe(|| assemble(&sources, pages)))
        .ok()
        .and_then(Result::ok)
        .ok_or("una de las páginas está dañada")?;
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

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
