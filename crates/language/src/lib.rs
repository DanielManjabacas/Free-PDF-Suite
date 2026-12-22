//! The texts of the apps, in the language of the system.
//!
//! Each language is a file in the folder `languages` of this crate. Users can add others, or change
//! these, with files of the same kind in a folder called `languages` next to the app.

use std::collections::HashMap;
use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Chooses a language instead of the system, for example `de`.
const VARIABLE: &str = "FREE_PDF_LANGUAGE";
const FALLBACK: &str = "en";

macro_rules! built_in {
    ($($code:literal)*) => {
        /// The languages that are always there: the official ones of the European Union.
        const BUILT_IN: &[(&str, &str)] =
            &[$(($code, include_str!(concat!("../languages/", $code, ".lang")))),*];
    };
}

built_in! {
    "bg" "cs" "da" "de" "el" "en" "es" "et" "fi" "fr" "ga" "hr" "hu" "it" "lt" "lv" "mt" "nl"
    "pl" "pt" "ro" "sk" "sl" "sv"
}

macro_rules! texts {
    ($($key:ident)*) => {
        /// Every text, by its key in the language files.
        pub struct Texts {
            $(pub $key: String,)*
        }

        impl Texts {
            #[cfg(test)]
            const KEYS: &[&str] = &[$(stringify!($key)),*];

            fn new(text: impl Fn(&str) -> String) -> Self {
                Self { $($key: text(stringify!($key)),)* }
            }
        }
    };
}

texts! {
    language ctrl delete menu_file menu_edit menu_view menu_tools quit go_to_page open_pdf drop_here accept cancel select_all page page_number
    protected_pdf password_question password_wrong cannot_read unsupported_encryption
    invalid_pdf first_page previous_page next_page last_page go_to_page_hint outline
    outline_hint no_outline untitled expand collapse zoom_in zoom_out actual_size fit_width
    search previous next searching no_results copy page_failed open_pdf_hint
    attach_pdf attach_pdf_hint new_project new_project_hint open_project open_project_hint save_project save_project_hint
    save_project_as project_type new_document unsaved unsaved_question save_and_continue
    discard sources sources_hint source_pages add_all add_hint add_page page_of_file
    page_in_use drag_hint remove_source source_in_use no_preview final_document final_pages
    view_grid view_column empty_final move_back move_forward rotate rotate_hint remove remove_hint export_pdf
    export_pdf_hint export_selected export_selected_hint split split_hint project_saved
    pdf_created pdfs_created split_stopped cannot_save is_original not_editable
    invalid_project newer_project damaged_page file_document file_project file_edited
    file_pages file_page
}

static TEXTS: OnceLock<Texts> = OnceLock::new();

/// The texts in the language of the user. The first call reads them.
pub fn texts() -> &'static Texts {
    TEXTS.get_or_init(|| {
        let chosen = std::env::var(VARIABLE).ok();
        let packs =
            std::env::current_exe().ok().and_then(|app| Some(app.parent()?.join("languages")));
        load(chosen.into_iter().chain(sys_locale::get_locales()), packs.as_deref())
    })
}

/// Uses a built-in language whatever the system says. For tests, before anything calls `texts`.
pub fn force(code: &str) {
    TEXTS.get_or_init(|| load([code.to_owned()], None));
}

/// Replaces the words in braces of a text.
pub fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = values.iter().find_map(|(name, value)| {
            let after = rest[1..].strip_prefix(name)?.strip_prefix('}')?;
            Some((value, after))
        });
        if let Some((value, after)) = value {
            result.push_str(&value.to_string());
            rest = after;
        } else {
            result.push('{');
            rest = &rest[1..];
        }
    }
    result + rest
}

/// Adds the key to press with Ctrl to a hint.
pub fn with_ctrl(hint: &str, key: &str) -> String {
    format!("{hint} ({} {key})", texts().ctrl)
}

/// Takes the first of the wanted languages that there is, given as tags such as `es-ES`.
fn load(wanted: impl IntoIterator<Item = String>, packs: Option<&Path>) -> Texts {
    let english = parse(built_in(FALLBACK).expect("English is built in"));
    let found = wanted.into_iter().find_map(|tag| {
        let tag = tag.replace('_', "-").to_lowercase();
        // For `pt-BR`, a pack for exactly that comes before one for `pt`.
        let main = tag.split('-').next().unwrap_or_default().to_owned();
        [tag, main].into_iter().find_map(|code| {
            let pack = packs.and_then(|folder| read_pack(folder, &code));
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

fn built_in(code: &str) -> Option<&'static str> {
    BUILT_IN.iter().find(|(other, _)| *other == code).map(|(_, texts)| *texts)
}

fn read_pack(folder: &Path, code: &str) -> Option<HashMap<String, String>> {
    let same = |path: &PathBuf| {
        path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lang"))
            && path.file_stem().is_some_and(|stem| {
                stem.to_string_lossy().replace('_', "-").eq_ignore_ascii_case(code)
            })
    };
    let path = fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(same)?;
    let texts = fs::read(path).ok()?;
    Some(parse(&String::from_utf8_lossy(&texts)))
}

/// Reads lines such as `key = text`. Others, and empty texts, don't count.
fn parse(texts: &str) -> HashMap<String, String> {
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

    fn name(wanted: &[&str], packs: Option<&Path>) -> String {
        load(wanted.iter().map(|&tag| tag.to_owned()), packs).language
    }

    /// The words in braces, in alphabetical order.
    fn placeholders(text: &str) -> Vec<&str> {
        let mut words: Vec<&str> =
            text.split('{').skip(1).map(|part| part.split('}').next().unwrap()).collect();
        words.sort_unstable();
        words
    }

    #[test]
    fn languages_are_complete() {
        assert_eq!(BUILT_IN.len(), 24);
        let english = parse(built_in(FALLBACK).unwrap());
        for (code, texts) in BUILT_IN {
            let texts = parse(texts);
            assert_eq!(texts.len(), Texts::KEYS.len(), "{code}");
            for key in Texts::KEYS {
                let text = texts.get(*key).unwrap_or_else(|| panic!("{code} lacks {key}"));
                assert_eq!(placeholders(text), placeholders(&english[*key]), "{code}, {key}");
                if key.starts_with("file_") {
                    assert!(!text.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']));
                }
            }
        }
    }

    #[test]
    fn chooses_the_first_language_that_there_is() {
        assert_eq!(name(&["es-ES", "en-US"], None), "Español");
        assert_eq!(name(&["PT_br"], None), "Português");
        assert_eq!(name(&["ja-JP", "fr-CA"], None), "Français");
        assert_eq!(name(&["ja-JP"], None), "English");
        assert_eq!(name(&[], None), "English");
    }

    #[test]
    fn packs_add_and_change_languages() {
        let folder = std::env::temp_dir().join(format!("languages-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("CA.lang"),
            "\u{feff}language = Català\r\n# accept = no\r\naccept=D’acord\r\n",
        )
        .unwrap();
        fs::write(folder.join("es_MX.lang"), "language = Español de México").unwrap();
        let catalan = load(["ca-ES".to_owned()], Some(&folder));
        assert_eq!(
            (&*catalan.language, &*catalan.accept, &*catalan.next),
            ("Català", "D’acord", "Next")
        );
        assert_eq!(name(&["es-MX"], Some(&folder)), "Español de México");
        assert_eq!(name(&["es-ES"], Some(&folder)), "Español");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn fills_each_word_once() {
        let filled = fill("{a} {b} {c}", &[("a", &"{b}"), ("b", &2)]);
        assert_eq!(filled, "{b} 2 {c}");
    }
}
