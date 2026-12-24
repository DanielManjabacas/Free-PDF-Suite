//! The texts of the apps, in the language that the user chose or the one of the system.
//!
//! Each language is a file in the folder `languages` of this crate. Users can add others, or change
//! these, with files of the same kind: language packs.

mod store;

use std::fmt::Display;
use std::io;
use std::path::Path;
use std::sync::{OnceLock, PoisonError, RwLock};

pub use store::{Language, PackError};

use store::Store;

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
            const KEYS: &[&str] = &[$(stringify!($key)),*];

            fn new(text: impl Fn(&str) -> String) -> Self {
                Self { $($key: text(stringify!($key)),)* }
            }

            fn entries(&self) -> Vec<(&'static str, &str)> {
                vec![$((stringify!($key), &*self.$key)),*]
            }
        }
    };
}

texts! {
    language ctrl delete menu_file menu_edit menu_view menu_tools quit go_to_page menu_language system_language add_pack create_pack create_pack_hint pack_created invalid_pack language_pack open_pdf drop_here accept cancel select_all page page_number
    protected_pdf password_question password_wrong cannot_read unsupported_encryption
    invalid_pdf first_page previous_page next_page last_page go_to_page_hint outline
    outline_hint no_outline untitled expand collapse zoom_in zoom_out actual_size fit_width
    search previous next searching no_results copy page_failed print printing print_progress print_failed edit_document editor_missing editor_failed
    make_default menu_help check_updates auto_update app_version new_version
    newest_version downloading_update update_ready update_available update_page update_failed
    open_pdf_hint
    attach_pdf attach_pdf_hint new_project new_project_hint open_project open_project_hint save_project save_project_hint
    save_project_as project_type new_document unsaved unsaved_question save_and_continue
    discard sources sources_hint source_pages add_all add_hint add_page page_of_file
    page_in_use drag_hint remove_source source_in_use no_preview final_document final_pages
    view_grid view_column undo redo add_text add_note add_note_hint highlight highlight_hint fill_form fill_form_hint draw sign sign_hint
    add_image signature signature_hint use_signature use_image clear done write_here text_size
    thickness color resize remove_paper remove_paper_hint place_hint draw_hint note image
    drawing images invalid_image blank_page blank_page_hint watermark watermark_hint text size
    opacity angle all_pages selected_pages choose_image apply remove_watermark empty_final
    move_back move_forward rotate rotate_hint remove remove_hint export_pdf export_pdf_hint
    export_selected export_selected_hint export_smaller export_smaller_hint quality_high
    quality_medium quality_low smaller_created file_smaller split split_hint project_saved pdf_created pdfs_created
    split_stopped cannot_save is_original not_editable invalid_project newer_project
    damaged_page file_document file_project file_edited file_pages file_page
}

static STORE: OnceLock<Store> = OnceLock::new();
static TEXTS: RwLock<Option<&'static Texts>> = RwLock::new(None);
static CHOICE: RwLock<Option<String>> = RwLock::new(None);

fn store() -> &'static Store {
    STORE.get_or_init(Store::of_system)
}

/// The texts in the language of the user. The first call reads them.
pub fn texts() -> &'static Texts {
    if let Some(texts) = *TEXTS.read().unwrap_or_else(PoisonError::into_inner) {
        return texts;
    }
    let mut texts = TEXTS.write().unwrap_or_else(PoisonError::into_inner);
    texts.get_or_insert_with(|| {
        *CHOICE.write().unwrap_or_else(PoisonError::into_inner) = store().choice();
        Box::leak(Box::new(store().load_at_start()))
    })
}

/// All languages that there are, by name.
pub fn languages() -> Vec<Language> {
    store().languages()
}

/// The code of the language that the user chose, or nothing for the one of the system.
pub fn choice() -> Option<String> {
    CHOICE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Changes the language now and for the next time. Without a code, it is the one of the system.
/// If there is an error, the language changes only until the app is closed.
pub fn choose(code: Option<String>) -> io::Result<()> {
    let saved = store().save_choice(code.as_deref());
    // Texts are borrowed everywhere, so the old ones stay. They are small.
    let texts = Box::leak(Box::new(store().load(code.clone())));
    *TEXTS.write().unwrap_or_else(PoisonError::into_inner) = Some(texts);
    *CHOICE.write().unwrap_or_else(PoisonError::into_inner) = code;
    saved
}

/// Keeps a copy of a language pack for both apps, and returns the code of its language.
pub fn add_pack(path: &Path) -> Result<String, PackError> {
    store().add_pack(path)
}

/// The current texts as a language pack, to translate them.
pub fn pack() -> String {
    store::pack_of(texts())
}

/// Uses a built-in language whatever the system says, and saves nothing. For tests, before
/// anything calls `texts`.
pub fn force(code: &str) {
    let store = STORE.get_or_init(Store::default);
    let mut texts = TEXTS.write().unwrap_or_else(PoisonError::into_inner);
    texts.get_or_insert_with(|| Box::leak(Box::new(store.load(Some(code.to_owned())))));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{built_in, parse};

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
    fn fills_each_word_once() {
        let filled = fill("{a} {b} {c}", &[("a", &"{b}"), ("b", &2)]);
        assert_eq!(filled, "{b} 2 {c}");
    }
}
