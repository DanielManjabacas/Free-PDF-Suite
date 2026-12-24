//! Prints PDFs, on the printer that the user chooses in the dialog of Windows.

#[cfg(windows)]
mod device;
#[cfg(not(windows))]
mod no_device;
#[cfg(not(windows))]
use no_device as device;

// Without a system to print on, only the tests use these.
#[cfg_attr(not(windows), allow(dead_code))]
mod layout;
#[cfg_attr(not(windows), allow(dead_code))]
mod strips;

use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};

use language::texts;

use device::Device;

/// Whether this system can print.
pub const AVAILABLE: bool = cfg!(windows);

/// A printer that waits for its pages. It prints nothing if it is dropped.
pub struct Job {
    device: Device,
    pages: Range<usize>,
}

/// Asks the user for a printer and its options. Returns nothing if they cancel. Call it on the
/// thread of the window, which waits for the answer.
///
/// `name` is for the list of what is being printed, and `count` is how many pages there are.
pub fn choose(name: &str, count: usize) -> Result<Option<Job>, String> {
    device::choose(name, count)
}

impl Job {
    /// Prints a PDF on a thread of its own.
    pub fn start(self, data: Arc<Vec<u8>>, password: String) -> Printing {
        // Deeply nested documents recurse a lot while they are drawn.
        const STACK_SIZE: usize = 32 * 1024 * 1024;

        let state = Arc::new(State::default());
        let count = self.pages.len();
        let thread = thread::Builder::new()
            .name("printing".to_owned())
            .stack_size(STACK_SIZE)
            .spawn({
                let state = state.clone();
                move || print(self, data, &password, &state)
            })
            .expect("the system can start a thread");
        Printing { state, count, thread: Some(thread) }
    }
}

#[derive(Default)]
struct State {
    pages_done: AtomicUsize,
    cancelled: AtomicBool,
}

/// Something that is being printed. If it is dropped, that waits until everything is printed.
pub struct Printing {
    state: Arc<State>,
    count: usize,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Printing {
    /// How many pages have been printed, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        (self.state.pages_done.load(Ordering::Relaxed), self.count)
    }

    /// Stops before the next page.
    pub fn cancel(&self) {
        self.state.cancelled.store(true, Ordering::Relaxed);
    }

    /// Returns how it went, once it has ended.
    pub fn result(&mut self) -> Option<Result<(), String>> {
        let thread = self.thread.take_if(|thread| thread.is_finished())?;
        Some(thread.join().unwrap_or_else(|_| Err(texts().page_failed.clone())))
    }
}

impl Drop for Printing {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn print(mut job: Job, data: Arc<Vec<u8>>, password: &str, state: &State) -> Result<(), String> {
    let failed = || texts().page_failed.clone();
    // The engine reads untrusted files. A bug in it must not take the app down.
    let opened = catch_unwind(|| {
        engine::open(data, password).map(|document| {
            let sizes = document.page_sizes();
            (document, sizes)
        })
    });
    let (document, sizes) = opened.ok().and_then(Result::ok).ok_or_else(failed)?;
    let paper = job.device.paper();
    for (page, &size) in sizes.iter().enumerate().take(job.pages.end).skip(job.pages.start) {
        if state.cancelled.load(Ordering::Relaxed) {
            return Ok(());
        }
        let place = paper.place(size);
        let draw = || document.render(page, paper.image_scale(place), usize::MAX);
        let image = catch_unwind(AssertUnwindSafe(draw)).map_err(|_| failed())?;
        job.device.print_page(image, place)?;
        state.pages_done.fetch_add(1, Ordering::Relaxed);
    }
    job.device.finish()
}
