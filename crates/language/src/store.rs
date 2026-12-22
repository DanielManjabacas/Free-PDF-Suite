//! The languages that there are, and the one that the user chose. Both apps share them.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::{BUILT_IN, FALLBACK, Texts};

/// Chooses a language instead of the system, for example `de`.
const VARIABLE: &str = "FREE_PDF_LANGUAGE";
const EXTENSION: &str = "lang";

/// A language that the user can choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    /// Such as `es`.
    pub code: String,
    /// What it calls itself.
    pub name: String,
}

pub enum PackError {
    /// The file is not a language pack, or is not named after a language.
    Invalid,
    Io(io::Error),
}

/// Where languages come from, besides the built-in ones.
#[derive(Default)]
pub struct Store {
    /// The folder of the user, for the choice and the packs that are added from the apps.
    user: Option<PathBuf>,
    /// The folder of the packs that come with the app.
    beside_app: Option<PathBuf>,
}

impl Store {
    pub fn of_system() -> Self {
        let settings = if cfg!(windows) {
            env::var_os("APPDATA").map(PathBuf::from)
        } else {
            let home = || Some(PathBuf::from(env::var_os("HOME")?).join(".config"));
            env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(home)
        };
        let app = env::current_exe().ok();
        Self {
            user: settings.map(|folder| folder.join("Free PDF Suite")),
            beside_app: app.and_then(|app| Some(app.parent()?.join("languages"))),
        }
    }

    /// The folders with packs. The first ones come before the others.
    fn packs(&self) -> impl Iterator<Item = PathBuf> {
        let user = self.user.as_ref().map(|folder| folder.join("languages"));
        user.into_iter().chain(self.beside_app.clone())
    }

    /// The code of the language that the user chose, if it is not the one of the system.
    pub fn choice(&self) -> Option<String> {
        let choice = fs::read_to_string(self.user.as_ref()?.join("language.txt")).ok()?;
        Some(choice.trim().to_owned()).filter(|choice| !choice.is_empty())
    }

    pub fn save_choice(&self, code: Option<&str>) -> io::Result<()> {
        let Some(folder) = &self.user else { return Ok(()) };
        fs::create_dir_all(folder)?;
        fs::write(folder.join("language.txt"), code.unwrap_or_default())
    }

    /// The texts to use with this choice.
    pub fn load(&self, choice: Option<String>) -> Texts {
        self.load_first(choice.into_iter().chain(sys_locale::get_locales()))
    }

    /// The texts to start an app with.
    pub fn load_at_start(&self) -> Texts {
        let variable = env::var(VARIABLE).ok();
        self.load_first(variable.into_iter().chain(self.choice()).chain(sys_locale::get_locales()))
    }

    /// Takes the first of the wanted languages that there is, given as tags such as `es-ES`.
    fn load_first(&self, wanted: impl IntoIterator<Item = String>) -> Texts {
        let english = parse(built_in(FALLBACK).expect("English is built in"));
        let found = wanted.into_iter().find_map(|tag| {
            let tag = normalize(&tag);
            // For `pt-BR`, a pack for exactly that comes before one for `pt`.
            let main = tag.split('-').next().unwrap_or_default().to_owned();
            [tag, main].into_iter().find_map(|code| {
                let pack = self.packs().find_map(|folder| read_pack(&folder, &code));
                let built_in = built_in(&code).map(parse);
                if pack.is_none() && built_in.is_none() {
                    return None;
                }
                // A pack can change only some texts.
                let mut texts = built_in.unwrap_or_default();
                texts.extend(pack.unwrap_or_default());
                Some(texts)
            })
        });
        let found = found.unwrap_or_default();
        Texts::new(|key| found.get(key).or_else(|| english.get(key)).cloned().unwrap_or_default())
    }

    /// All languages by name.
    pub fn languages(&self) -> Vec<Language> {
        let mut names: HashMap<String, String> = BUILT_IN
            .iter()
            .filter_map(|(code, texts)| {
                Some(((*code).to_owned(), parse(texts).remove("language")?))
            })
            .collect();
        for folder in self.packs() {
            for path in files(&folder) {
                if let Some(code) = code_of(&path)
                    && !names.contains_key(&code)
                {
                    // The user may have left the name of the language that was translated.
                    let name = read(&path).and_then(|mut pack| pack.remove("language"));
                    let name = name.map_or(code.clone(), |name| format!("{name} ({code})"));
                    names.insert(code, name);
                }
            }
        }
        let mut languages: Vec<Language> =
            names.into_iter().map(|(code, name)| Language { code, name }).collect();
        languages.sort_by_key(|language| language.name.to_lowercase());
        languages
    }

    /// Copies a pack to the folder of the user, and returns the code of its language.
    pub fn add_pack(&self, path: &Path) -> Result<String, PackError> {
        let code = code_of(path).ok_or(PackError::Invalid)?;
        // Read it all first, because it can be the file that is already there.
        let bytes = fs::read(path).map_err(PackError::Io)?;
        let texts = parse(&String::from_utf8_lossy(&bytes));
        if !Texts::KEYS.iter().any(|key| texts.contains_key(*key)) {
            return Err(PackError::Invalid);
        }
        if let Some(folder) = &self.user {
            let folder = folder.join("languages");
            fs::create_dir_all(&folder).map_err(PackError::Io)?;
            fs::write(folder.join(format!("{code}.{EXTENSION}")), bytes).map_err(PackError::Io)?;
        }
        Ok(code)
    }
}

/// A complete pack with these texts, to translate them.
pub fn pack_of(texts: &Texts) -> String {
    let values: HashMap<&str, &str> = texts.entries().into_iter().collect();
    let english = built_in(FALLBACK).expect("English is built in");
    let lines = english.lines().map(|line| {
        let key = line.split_once(" = ").map(|(key, _)| key);
        match key.and_then(|key| Some((key, values.get(key)?))) {
            Some((key, value)) => format!("{key} = {value}"),
            None => line.to_owned(),
        }
    });
    // Notepad shows files without \r well only since Windows 10.
    lines.map(|line| line + "\r\n").collect()
}

pub fn built_in(code: &str) -> Option<&'static str> {
    BUILT_IN.iter().find(|(other, _)| *other == code).map(|(_, texts)| *texts)
}

fn normalize(tag: &str) -> String {
    tag.replace('_', "-").to_lowercase()
}

/// The code of the language of a pack, which is the name of its file.
fn code_of(path: &Path) -> Option<String> {
    let extension = path.extension()?;
    let code = normalize(path.file_stem()?.to_str()?);
    let main = code.split('-').next()?;
    let valid = extension.eq_ignore_ascii_case(EXTENSION)
        && (2..=3).contains(&main.len())
        && code.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    valid.then_some(code)
}

fn files(folder: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path())
}

fn read_pack(folder: &Path, code: &str) -> Option<HashMap<String, String>> {
    read(&files(folder).find(|path| code_of(path).as_deref() == Some(code))?)
}

fn read(path: &Path) -> Option<HashMap<String, String>> {
    Some(parse(&String::from_utf8_lossy(&fs::read(path).ok()?)))
}

/// Reads lines such as `key = text`. Others, and empty texts, don't count.
pub fn parse(texts: &str) -> HashMap<String, String> {
    // Notepad can put this mark at the start.
    let lines = texts.trim_start_matches('\u{feff}').lines();
    lines
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, text)| (key.trim().to_owned(), text.trim().to_owned()))
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(test: &str) -> Store {
        let folder = env::temp_dir().join(format!("free-pdf-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let beside_app = folder.join("app");
        fs::create_dir_all(&beside_app).unwrap();
        Store { user: Some(folder), beside_app: Some(beside_app) }
    }

    fn name(store: &Store, wanted: &[&str]) -> String {
        store.load_first(wanted.iter().map(|&tag| tag.to_owned())).language
    }

    #[test]
    fn chooses_the_first_language_that_there_is() {
        let store = Store::default();
        assert_eq!(name(&store, &["es-ES", "en-US"]), "Español");
        assert_eq!(name(&store, &["PT_br"]), "Português");
        assert_eq!(name(&store, &["ja-JP", "fr-CA"]), "Français");
        assert_eq!(name(&store, &["ja-JP"]), "English");
        assert_eq!(name(&store, &[]), "English");
    }

    #[test]
    fn packs_beside_the_app_add_and_change_languages() {
        let store = store("beside");
        let folder = store.beside_app.clone().unwrap();
        let pack = "\u{feff}language = Català\r\n# accept = no\r\naccept=D’acord\r\n";
        fs::write(folder.join("CA.lang"), pack).unwrap();
        fs::write(folder.join("es_MX.lang"), "language = Español de México").unwrap();
        let catalan = store.load_first(["ca-ES".to_owned()]);
        assert_eq!(
            (&*catalan.language, &*catalan.accept, &*catalan.next),
            ("Català", "D’acord", "Next")
        );
        assert_eq!(name(&store, &["es-MX"]), "Español de México");
        assert_eq!(name(&store, &["es-ES"]), "Español");
        fs::remove_dir_all(store.user.unwrap()).unwrap();
    }

    #[test]
    fn remembers_the_choice() {
        let store = store("choice");
        assert_eq!(store.choice(), None);
        store.save_choice(Some("fr")).unwrap();
        assert_eq!(store.choice().as_deref(), Some("fr"));
        assert_eq!(store.load(store.choice()).language, "Français");
        store.save_choice(None).unwrap();
        assert_eq!(store.choice(), None);
        fs::remove_dir_all(store.user.unwrap()).unwrap();
    }

    #[test]
    fn adds_packs() {
        let store = store("add");
        let folder = store.user.clone().unwrap();
        let languages = store.languages().len();
        assert_eq!(languages, BUILT_IN.len());

        let path = folder.join("ca.lang");
        let spanish = store.load_first(["es".to_owned()]);
        let pack = pack_of(&spanish);
        assert_eq!(parse(&pack), parse(built_in("es").unwrap()));
        fs::write(&path, pack.replace("Español", "Català")).unwrap();
        assert!(matches!(store.add_pack(&path).as_deref(), Ok("ca")));
        assert_eq!(name(&store, &["ca"]), "Català");
        let catalan = Language { code: "ca".to_owned(), name: "Català (ca)".to_owned() };
        assert!(store.languages().contains(&catalan));
        assert_eq!(store.languages().len(), languages + 1);
        // The pack that is already there does not get lost.
        let installed = folder.join("languages").join("ca.lang");
        assert!(store.add_pack(&installed).is_ok());
        assert_eq!(name(&store, &["ca"]), "Català");

        for (name, content) in [("oc.lang", "nothing"), ("notes.lang", "next = a"), ("oc.txt", "")]
        {
            fs::write(folder.join(name), content).unwrap();
            assert!(matches!(store.add_pack(&folder.join(name)), Err(PackError::Invalid)));
        }
        assert!(matches!(store.add_pack(&folder.join("gl.lang")), Err(PackError::Io(_))));
        fs::remove_dir_all(folder).unwrap();
    }
}
