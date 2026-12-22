//! Keeps the installed apps up to date with the versions on GitHub.
//!
//! An app looks for a new version in the background once a day, and downloads its installer. The
//! installer runs when the last window of both apps closes, so it never interrupts anything. Apps
//! that are not installed only tell that there is a new version.

mod releases;
mod version;

use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

pub use version::Version;

use releases::Releases;

/// The page to download the apps from.
pub const PAGE: &str = "https://github.com/DanielManjabacas/Free-PDF-Suite/releases";

const DAY: Duration = Duration::from_hours(24);
/// The app starts faster if it has the computer for itself.
const START: Duration = Duration::from_secs(3);
/// No questions, no closing of apps, and no icon again on the desktop if the user removed it.
const OPTIONS: [&str; 6] = [
    "/VERYSILENT",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/NOCLOSEAPPLICATIONS",
    "/CURRENTUSER",
    "/MERGETASKS=!desktopicon",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing to tell.
    Quiet,
    Checking,
    Downloading(Version),
    /// It gets installed when the apps close.
    Ready(Version),
    /// The app is not installed, so the user has to download it.
    Available(Version),
    /// There is nothing newer.
    Newest,
    Failed(String),
}

/// The updates of this app. Copies are the same updates. The default does nothing.
#[derive(Clone, Default)]
pub struct Updates(Option<Arc<Inner>>, Option<State>);

struct Inner {
    releases: Releases,
    current: Version,
    /// Whether the installer put the app where it is.
    installed: bool,
    /// The file that says whether to update.
    setting: PathBuf,
    /// The folder for downloads and for what both apps have to know.
    folder: PathBuf,
    state: Mutex<State>,
    /// Locked by a check, so that there is one at a time.
    checking: Mutex<()>,
    /// Tells the other app, while it is locked, that this one is open.
    open: Mutex<Option<File>>,
}

impl Updates {
    /// The updates of the app that runs, if the system has the folders for it.
    pub fn of_system() -> Self {
        let folder = |variable| Some(PathBuf::from(std::env::var_os(variable)?));
        let place = |variable| folder(variable).map(|folder| folder.join("Free PDF Suite"));
        let (Some(settings), Some(data)) = (place("APPDATA"), place("LOCALAPPDATA")) else {
            return Self::default();
        };
        Self::new(
            Releases::on_github(),
            Version::current(),
            installed(),
            settings.join("updates.txt"),
            data.join("updates"),
        )
    }

    /// Updates that always say the same and do nothing. For tests.
    pub fn in_state(state: State) -> Self {
        Self(None, Some(state))
    }

    fn new(
        releases: Releases,
        current: Version,
        installed: bool,
        setting: PathBuf,
        folder: PathBuf,
    ) -> Self {
        let inner = Inner {
            releases,
            current,
            installed,
            setting,
            folder,
            state: Mutex::new(State::Quiet),
            checking: Mutex::default(),
            open: Mutex::default(),
        };
        // Without the lock another app could update while this one is open, and the installer would
        // then give up by itself.
        *lock(&inner.open) = inner.mark_open().ok();
        if installed {
            inner.clean();
        }
        Self(Some(Arc::new(inner)), None)
    }

    /// Looks for a new version in the background, if it is time to and the user has not said no.
    /// Problems are not shown, because nobody asked. `changed` runs when there is news.
    pub fn start(&self, changed: impl Fn() + Send + 'static) {
        let Some(inner) = self.0.clone().filter(|inner| inner.installed && inner.automatic())
        else {
            return;
        };
        if let Some(version) = inner.downloaded() {
            *lock(&inner.state) = State::Ready(version);
        }
        if inner.checked_today() {
            return;
        }
        thread::spawn(move || {
            thread::sleep(START);
            let new = inner.check(|_| {});
            // The user may have said no in the meantime.
            if matches!(new, State::Ready(_)) && inner.automatic() {
                *lock(&inner.state) = new;
                changed();
            }
        });
    }

    /// Looks for a new version now, because the user wants to. `changed` runs at each step.
    pub fn check(&self, changed: impl Fn() + Send + 'static) {
        let Some(inner) = self.0.clone() else { return };
        {
            let mut state = lock(&inner.state);
            if matches!(*state, State::Checking | State::Downloading(_)) {
                return;
            }
            *state = State::Checking;
        }
        thread::spawn(move || {
            let tell = |state| {
                *lock(&inner.state) = state;
                changed();
            };
            tell(inner.check(tell));
        });
    }

    pub fn state(&self) -> State {
        let fixed = || self.1.clone().unwrap_or(State::Quiet);
        self.0.as_ref().map_or_else(fixed, |inner| lock(&inner.state).clone())
    }

    /// Whether the app can update itself, and not only tell about new versions.
    pub fn can_install(&self) -> bool {
        self.0.as_ref().is_some_and(|inner| inner.installed)
    }

    /// Whether the app updates itself without being asked.
    pub fn automatic(&self) -> bool {
        self.0.as_ref().is_some_and(|inner| inner.automatic())
    }

    /// Saves whether the app updates itself, for both apps. Without it, a version that is ready
    /// waits until the user asks for it.
    pub fn set_automatic(&self, on: bool) -> io::Result<()> {
        let Some(inner) = &self.0 else { return Ok(()) };
        if !on {
            *lock(&inner.state) = State::Quiet;
        }
        if let Some(folder) = inner.setting.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&inner.setting, if on { "on" } else { "off" })
    }

    /// Installs the new version, if there is one and no other window is open. Call it when the
    /// window is gone, and end the app then.
    pub fn finish(&self) {
        if let Some(mut command) = self.0.as_ref().and_then(|inner| inner.installation()) {
            // The next time that an app closes is another chance.
            let _ = command.spawn();
        }
    }
}

impl Inner {
    fn automatic(&self) -> bool {
        fs::read_to_string(&self.setting).map_or(true, |setting| setting.trim() != "off")
    }

    /// The file whose date is the one of the last check.
    fn checked(&self) -> PathBuf {
        self.folder.join("checked")
    }

    fn checked_today(&self) -> bool {
        let date = fs::metadata(self.checked()).and_then(|file| file.modified());
        // A date in the future, after a change of the clock, doesn't count.
        date.is_ok_and(|date| SystemTime::now().duration_since(date).is_ok_and(|age| age < DAY))
    }

    fn installer(&self, version: Version) -> PathBuf {
        self.folder.join(format!("{version}.exe"))
    }

    /// The versions whose installers are there.
    fn installers(&self) -> Vec<Version> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let versions =
            files.filter_map(|file| file.file_name().to_str()?.strip_suffix(".exe")?.parse().ok());
        versions.collect()
    }

    fn downloaded(&self) -> Option<Version> {
        self.installers().into_iter().max().filter(|version| *version > self.current)
    }

    /// Removes the installers that are not needed any more, and downloads that did not end.
    fn clean(&self) {
        for version in self.installers() {
            if version <= self.current {
                let _ = fs::remove_file(self.installer(version));
            }
        }
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let date = file.metadata().and_then(|file| file.modified());
            // The other app can be downloading a newer one.
            let old = date.is_ok_and(|date| date.elapsed().is_ok_and(|age| age > DAY));
            if old && file.path().extension().is_some_and(|extension| extension == "part") {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    /// Looks for a new version, and downloads it if it can be installed. Returns how it ends.
    fn check(&self, tell: impl Fn(State)) -> State {
        let _one = lock(&self.checking);
        let check = || {
            let newest = self.releases.newest()?.filter(|newest| newest.version > self.current);
            fs::create_dir_all(&self.folder)?;
            let Some(newest) = newest else {
                File::create(self.checked())?;
                return Ok(State::Newest);
            };
            let version = newest.version;
            if !self.installed {
                return Ok(State::Available(version));
            }
            let path = self.installer(version);
            if !path.exists() {
                tell(State::Downloading(version));
                self.releases.download(&newest, &path)?;
            }
            File::create(self.checked())?;
            Ok(State::Ready(version))
        };
        check().unwrap_or_else(|error: io::Error| State::Failed(error.to_string()))
    }

    fn open_file(&self) -> io::Result<File> {
        fs::create_dir_all(&self.folder)?;
        File::options().create(true).truncate(false).write(true).open(self.folder.join("open"))
    }

    fn mark_open(&self) -> io::Result<File> {
        let file = self.open_file()?;
        file.try_lock_shared()?;
        Ok(file)
    }

    /// What installs the new version, if it can be done now.
    fn installation(&self) -> Option<Command> {
        // Takes this app out of the open ones, to see if there are others.
        *lock(&self.open) = None;
        let State::Ready(version) = lock(&self.state).clone() else { return None };
        self.open_file().ok()?.try_lock().ok()?;
        let mut command = Command::new(self.installer(version));
        command.args(OPTIONS);
        Some(command)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the installer put this app here, for this user. If it is for everyone, only an
/// administrator can update it.
#[cfg(windows)]
fn installed() -> bool {
    use std::path::Path;

    /// The installer has the same code: see `installer/setup.iss`.
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0A3C52-93B7-4C0E-9D0B-5B7D0C2F4A18}_is1";

    let place = windows_registry::CURRENT_USER
        .open(KEY)
        .and_then(|key| key.get_string("InstallLocation"))
        .ok();
    let app = std::env::current_exe().ok();
    let folder = app.as_deref().and_then(Path::parent);
    place.zip(folder).is_some_and(|(place, folder)| {
        let real = |path: &Path| fs::canonicalize(path).ok();
        real(Path::new(&place)).is_some_and(|place| real(folder) == Some(place))
    })
}

#[cfg(not(windows))]
fn installed() -> bool {
    false
}

#[cfg(test)]
mod tests;
