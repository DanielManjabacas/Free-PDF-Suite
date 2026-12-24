//! Reads the fields of forms, and fills them in in a new PDF.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream, decode_text_string, dictionary, text_string,
};

use crate::marks::{FACE, LINE_HEIGHT, line_width};
use crate::write_marks::{MarkWriter, number, numbers, page_matrix, to_view};

/// Tells the fields of a source apart. It is the same each time that the file is read.
pub type FieldId = (u32, u16);

/// What the user wrote in the fields of a source.
pub type Filled = BTreeMap<FieldId, FieldValue>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldValue {
    /// What a text field says, or the chosen option of a list.
    Text(String),
    /// The name of the state of a check box, or of the chosen button of a group.
    State(String),
}

/// The state of a check box that is not checked.
pub const OFF: &str = "Off";

/// The place of a field on a page. Fields can be in several places, which always say the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: FieldId,
    /// How the form calls it.
    pub name: String,
    /// The left, top, right and bottom sides, as the places of marks.
    pub area: [f32; 4],
    pub kind: FieldKind,
    /// The size of the letters, if the form says it.
    pub size: Option<f32>,
    /// Where lines of text go: 0 for the left, 1 for the middle and 2 for the right.
    pub alignment: u8,
    /// What the file says.
    pub value: FieldValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldKind {
    Text {
        multiline: bool,
        max_length: Option<usize>,
    },
    Check {
        /// The state of the field when this box is checked.
        state: String,
        /// Whether it is one of a group in which only one can be chosen.
        radio: bool,
    },
    Choice {
        /// What is kept in the file, and what is shown.
        options: Vec<(String, String)>,
        /// Whether other texts are fine too.
        editable: bool,
    },
}

const HIDDEN: i64 = 1 << 1;
const NOT_ON_SCREEN: i64 = 1 << 5;

const READ_ONLY: i64 = 1;
const MULTILINE: i64 = 1 << 12;
const PASSWORD: i64 = 1 << 13;
const RADIO: i64 = 1 << 15;
const PUSH_BUTTON: i64 = 1 << 16;
const COMBO: i64 = 1 << 17;
const EDITABLE: i64 = 1 << 18;
const FILE: i64 = 1 << 20;
const COMB: i64 = 1 << 24;

/// Lists the fields of a page that can be filled in. `page` must have what it takes from parents.
pub fn read(document: &Document, page: &Dictionary, rotation: i64) -> Vec<Field> {
    let Ok(annotations) = page.get_deref(b"Annots", document).and_then(Object::as_array) else {
        return Vec::new();
    };
    let to_page = page_matrix(page, rotation, document);
    let widgets = annotations.iter().filter_map(|it| it.as_reference().ok());
    widgets.filter_map(|id| read_widget(document, id, &to_page)).collect()
}

fn read_widget(document: &Document, id: ObjectId, to_page: &[f32; 6]) -> Option<Field> {
    let widget = document.get_dictionary(id).ok()?;
    if widget.get(b"Subtype").and_then(Object::as_name).ok()? != b"Widget"
        || integer(widget, b"F", document) & (HIDDEN | NOT_ON_SCREEN) != 0
    {
        return None;
    }
    let get = |key: &[u8]| inherited(document, widget, key);
    let flags = get(b"Ff").and_then(|flags| flags.as_i64().ok()).unwrap_or(0);
    if flags & READ_ONLY != 0 {
        return None;
    }
    let text = || get(b"V").and_then(|value| decode_text_string(value).ok()).unwrap_or_default();
    let (kind, value) = match get(b"FT")?.as_name().ok()? {
        b"Tx" if flags & (PASSWORD | FILE) == 0 => {
            let max_length = get(b"MaxLen").and_then(|length| length.as_i64().ok());
            let kind = FieldKind::Text {
                multiline: flags & MULTILINE != 0,
                max_length: max_length.and_then(|length| usize::try_from(length).ok()),
            };
            (kind, FieldValue::Text(text().replace("\r\n", "\n").replace('\r', "\n")))
        }
        b"Btn" if flags & PUSH_BUTTON == 0 => {
            let radio = flags & RADIO != 0;
            let state = on_state(document, widget).unwrap_or_else(|| "Yes".to_owned());
            let value = get(b"V").and_then(|value| value.as_name().ok());
            let value = value.map_or(OFF.to_owned(), name_to_text);
            (FieldKind::Check { state, radio }, FieldValue::State(value))
        }
        b"Ch" => {
            let editable = flags & COMBO != 0 && flags & EDITABLE != 0;
            let value = match get(b"V") {
                // Several can be chosen in some lists, but not here.
                Some(Object::Array(values)) => {
                    values.first().and_then(|value| decode_text_string(value).ok())
                }
                _ => Some(text()),
            };
            let kind = FieldKind::Choice { options: options(document, widget), editable };
            (kind, FieldValue::Text(value.unwrap_or_default()))
        }
        _ => return None,
    };
    let name = widget.get_deref(b"TU", document).ok().or_else(|| get(b"TU")).or_else(|| get(b"T"));
    let [x0, y0, x1, y1] = rect(widget, document)?;
    let [start, end] = [[x0, y0], [x1, y1]].map(|corner| to_view(to_page, corner));
    let style = Style::read(document, widget);
    Some(Field {
        id: field_of(document, id),
        name: name.and_then(|name| decode_text_string(name).ok()).unwrap_or_default(),
        area: [
            start[0].min(end[0]),
            start[1].min(end[1]),
            start[0].max(end[0]),
            start[1].max(end[1]),
        ],
        kind,
        size: Some(style.size).filter(|size| *size > 0.0),
        alignment: style.alignment,
        value,
    })
}

/// The field that a widget belongs to. It is often the widget itself.
fn field_of(document: &Document, widget: ObjectId) -> ObjectId {
    let Ok(dictionary) = document.get_dictionary(widget) else { return widget };
    match dictionary.get(b"Parent").and_then(Object::as_reference) {
        Ok(parent) if !dictionary.has(b"T") => parent,
        _ => widget,
    }
}

/// A value of a field, or of the group that it is in.
fn inherited<'a>(document: &'a Document, field: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut seen = HashSet::new();
    let mut node = field;
    loop {
        if let Ok(value) = node.get_deref(key, document) {
            return Some(value);
        }
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        if !seen.insert(parent) {
            return None;
        }
        node = document.get_dictionary(parent).ok()?;
    }
}

fn integer(dictionary: &Dictionary, key: &[u8], document: &Document) -> i64 {
    dictionary.get_deref(key, document).and_then(Object::as_i64).unwrap_or(0)
}

fn dictionary_in<'a>(
    dictionary: &'a Dictionary,
    key: &[u8],
    document: &'a Document,
) -> Option<&'a Dictionary> {
    dictionary.get_deref(key, document).and_then(Object::as_dict).ok()
}

fn floats(object: &Object, document: &Document) -> Vec<f32> {
    let items = object.as_array().map_or(&[][..], Vec::as_slice);
    let items = items.iter().filter_map(|item| document.dereference(item).ok());
    items.filter_map(|(_, item)| item.as_float().ok()).collect()
}

fn rect(widget: &Dictionary, document: &Document) -> Option<[f32; 4]> {
    let sides = floats(widget.get_deref(b"Rect", document).ok()?, document);
    let [x0, y0, x1, y1] = sides.try_into().ok()?;
    Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
}

/// Names can have any bytes, so each of them becomes one letter. The way back is `name`.
fn name_to_text(name: &[u8]) -> String {
    name.iter().map(|&byte| char::from(byte)).collect()
}

fn name(text: &str) -> Object {
    Object::Name(text.chars().map(|letter| u8::try_from(letter).unwrap_or(b'?')).collect())
}

/// The state in which a box is checked, if it has a picture for it.
fn on_state(document: &Document, widget: &Dictionary) -> Option<String> {
    let looks = dictionary_in(widget, b"AP", document)?;
    let states = dictionary_in(looks, b"N", document)?;
    let mut names = states.iter().map(|(name, _)| name_to_text(name));
    names.find(|name| name != OFF)
}

fn options(document: &Document, widget: &Dictionary) -> Vec<(String, String)> {
    let Some(Object::Array(options)) = inherited(document, widget, b"Opt") else {
        return Vec::new();
    };
    let read = |option: &Object| {
        let (_, option) = document.dereference(option).ok()?;
        let text = |option: &Object| {
            let (_, option) = document.dereference(option).ok()?;
            decode_text_string(option).ok()
        };
        match option {
            Object::Array(pair) => Some((text(pair.first()?)?, text(pair.get(1)?)?)),
            option => text(option).map(|text| (text.clone(), text)),
        }
    };
    options.iter().filter_map(read).collect()
}

/// How the text of a field looks.
struct Style {
    /// 0 if the text has to be as big as it fits.
    size: f32,
    /// The commands for its color.
    color: String,
    /// 0 for the left, 1 for the middle and 2 for the right.
    alignment: u8,
}

impl Style {
    fn read(document: &Document, widget: &Dictionary) -> Self {
        let form = document.catalog().ok().and_then(|it| dictionary_in(it, b"AcroForm", document));
        Self::with_defaults(document, widget, form)
    }

    fn with_defaults(document: &Document, widget: &Dictionary, form: Option<&Dictionary>) -> Self {
        let get = |key: &[u8]| {
            let default = || form?.get_deref(key, document).ok();
            inherited(document, widget, key).or_else(default)
        };
        let commands = get(b"DA").and_then(|commands| commands.as_str().ok()).unwrap_or_default();
        let commands = String::from_utf8_lossy(commands);
        let words: Vec<&str> = commands.split_ascii_whitespace().collect();
        let place = |command: &str| words.iter().rposition(|word| *word == command);
        let size = place("Tf").and_then(|end| words.get(end.checked_sub(1)?)?.parse().ok());
        let color = [("g", 1), ("rg", 3), ("k", 4)].into_iter().find_map(|(command, count)| {
            let end = place(command)?;
            let values = words.get(end.checked_sub(count)?..end)?;
            let valid = values.iter().all(|value| value.parse::<f32>().is_ok());
            valid.then(|| format!("{} {command}", values.join(" ")))
        });
        Self {
            size: size.filter(|size: &f32| size.is_finite()).unwrap_or(0.0).max(0.0),
            color: color.unwrap_or_else(|| "0 g".to_owned()),
            alignment: match get(b"Q").and_then(|it| it.as_i64().ok()) {
                Some(1) => 1,
                Some(2) => 2,
                _ => 0,
            },
        }
    }
}

/// Writes values in the fields of a new PDF, and draws them again. `form` has the defaults.
pub fn fill<'a>(
    output: &mut Document,
    form: &Dictionary,
    values: impl Iterator<Item = (ObjectId, &'a FieldValue)>,
    marks: &mut MarkWriter,
) {
    for (id, value) in values {
        let Ok(field) = output.get_dictionary(id).cloned() else { continue };
        let kids = field.get_deref(b"Kids", output).and_then(Object::as_array);
        let widgets: Vec<ObjectId> = match kids {
            Ok(kids) => kids.iter().filter_map(|kid| kid.as_reference().ok()).collect(),
            Err(_) => vec![id],
        };
        match value {
            FieldValue::Text(text) => {
                for widget in widgets {
                    if let Some(look) = text_look(output, form, widget, text, marks) {
                        let look = output.add_object(look);
                        if let Ok(widget) = output.get_dictionary_mut(widget) {
                            widget.set("AP", dictionary! { "N" => look });
                        }
                    }
                }
            }
            FieldValue::State(state) => {
                for widget in widgets {
                    set_state(output, widget, state);
                }
            }
        }
        if let Ok(field) = output.get_dictionary_mut(id) {
            field.set(
                "V",
                match value {
                    FieldValue::Text(text) => text_string(text),
                    FieldValue::State(state) => name(state),
                },
            );
            // The text with styles, and the numbers of the options, that the old value had.
            field.remove(b"RV");
            field.remove(b"I");
        }
    }
}

fn set_state(output: &mut Document, id: ObjectId, state: &str) {
    let Ok(widget) = output.get_dictionary(id).cloned() else { return };
    let own = match on_state(output, &widget) {
        Some(own) => own,
        None => {
            // The file leaves it to the reader to draw the box.
            let Some([x0, y0, x1, y1]) = rect(&widget, output) else { return };
            let (width, height) = (x1 - x0, y1 - y0);
            let frame = Frame::read(output, &widget);
            let side = width.min(height);
            let points = [(0.2, 0.5), (0.42, 0.25), (0.8, 0.78)].map(|(x, y)| {
                let corner = [(width - side) / 2.0, (height - side) / 2.0];
                numbers(&[corner[0] + x * side, corner[1] + y * side])
            });
            let [start, middle, end] = points;
            let empty = frame.commands(width, height);
            let checked = format!(
                "{empty}0 G {} w {start} m {middle} l {end} l S\n",
                number((side * 0.1).max(0.5))
            );
            let on = output.add_object(form_object(width, height, 0, checked, None));
            let off = output.add_object(form_object(width, height, 0, empty, None));
            let own = "Yes".to_owned();
            if let Ok(widget) = output.get_dictionary_mut(id) {
                let states = dictionary! { "Yes" => on, "Off" => off };
                widget.set("AP", dictionary! { "N" => states });
            }
            own
        }
    };
    if let Ok(widget) = output.get_dictionary_mut(id) {
        widget.set("AS", name(if own == state { state } else { OFF }));
    }
}

/// The background and the border of a field.
struct Frame {
    background: Option<String>,
    border: Option<String>,
    /// How wide the border is.
    width: f32,
    /// How the field is turned on its page, counterclockwise.
    quarter_turns: i64,
}

impl Frame {
    fn read(document: &Document, widget: &Dictionary) -> Self {
        let looks = dictionary_in(widget, b"MK", document);
        let color = |key: &[u8], commands: [&str; 3]| {
            let values = floats(looks?.get_deref(key, document).ok()?, document);
            let command = match values.len() {
                1 => commands[0],
                3 => commands[1],
                4 => commands[2],
                _ => return None,
            };
            Some(format!("{} {command}", numbers(&values)))
        };
        let style = dictionary_in(widget, b"BS", document);
        let width = style.and_then(|style| style.get_deref(b"W", document).ok()?.as_float().ok());
        let turned = looks.map_or(0, |looks| integer(looks, b"R", document));
        Self {
            background: color(b"BG", ["g", "rg", "k"]),
            border: color(b"BC", ["G", "RG", "K"]),
            width: width.unwrap_or(1.0).max(0.0),
            quarter_turns: turned.div_euclid(90).rem_euclid(4),
        }
    }

    fn commands(&self, width: f32, height: f32) -> String {
        let mut commands = String::new();
        if let Some(color) = &self.background {
            let _ = writeln!(commands, "{color} 0 0 {} re f", numbers(&[width, height]));
        }
        if let Some(color) = self.border.as_ref().filter(|_| self.width > 0.0) {
            let line = self.width;
            let sides = [line / 2.0, line / 2.0, width - line, height - line];
            let _ = writeln!(commands, "{color} {} w {} re S", number(line), numbers(&sides));
        }
        commands
    }
}

/// Makes a drawing for a widget. `width` and `height` are the ones before it is turned.
fn form_object(
    width: f32,
    height: f32,
    quarter_turns: i64,
    commands: String,
    font: Option<ObjectId>,
) -> Stream {
    let matrix = match quarter_turns {
        1 => [0.0, 1.0, -1.0, 0.0, height, 0.0],
        2 => [-1.0, 0.0, 0.0, -1.0, width, height],
        3 => [0.0, -1.0, 1.0, 0.0, 0.0, width],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let mut resources = Dictionary::new();
    if let Some(font) = font {
        resources.set("Font", dictionary! { "F" => font });
    }
    let dictionary = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => [0.0, 0.0, width, height].map(Object::from).to_vec(),
        "Matrix" => matrix.map(Object::from).to_vec(),
        "Resources" => resources,
    };
    Stream::new(dictionary, commands.into_bytes())
}

/// Draws a text field, or a list with an option chosen.
fn text_look(
    output: &Document,
    form: &Dictionary,
    id: ObjectId,
    value: &str,
    marks: &mut MarkWriter,
) -> Option<Stream> {
    let widget = output.get_dictionary(id).ok()?;
    let [x0, y0, x1, y1] = rect(widget, output)?;
    let frame = Frame::read(output, widget);
    let (mut width, mut height) = (x1 - x0, y1 - y0);
    if frame.quarter_turns % 2 == 1 {
        (width, height) = (height, width);
    }
    let style = Style::with_defaults(output, widget, Some(form));
    let get = |key: &[u8]| inherited(output, widget, key).and_then(|it| it.as_i64().ok());
    let flags = get(b"Ff").unwrap_or(0);
    let is_choice = inherited(output, widget, b"FT")
        .and_then(|kind| kind.as_name().ok())
        .is_some_and(|kind| kind == b"Ch");

    let space = 2.0 * frame.width.max(1.0);
    let room = [(width - 2.0 * space).max(1.0), (height - 2.0 * frame.width).max(1.0)];
    let mut commands = frame.commands(width, height);
    let inside = [frame.width, frame.width, width - 2.0 * frame.width, room[1]];
    let _ = writeln!(commands, "/Tx BMC q {} re W n", numbers(&inside));

    let ascent = f32::from(FACE.ascender()) / f32::from(FACE.units_per_em());
    let descent = f32::from(FACE.descender()) / f32::from(FACE.units_per_em());
    let start = |line: &str, size: f32| {
        let free = width - 2.0 * space - line_width(line, size);
        space
            + match style.alignment {
                1 => free / 2.0,
                2 => free,
                _ => 0.0,
            }
    };
    // Each piece of text, with the left end of its line.
    let mut pieces: Vec<(String, [f32; 2])> = Vec::new();
    let mut size = style.size;
    if is_choice && flags & COMBO == 0 {
        if size == 0.0 {
            size = 12.0;
        }
        let options = options(output, widget);
        let line = size * LINE_HEIGHT;
        let chosen = options.iter().position(|(kept, _)| kept == value);
        let visible = ((room[1] / line) as usize).max(1);
        let first = chosen.map_or(0, |chosen| (chosen + 1).saturating_sub(visible));
        for (index, (_, shown)) in options.iter().enumerate().skip(first).take(visible + 1) {
            let top = height - frame.width - (index - first) as f32 * line;
            if chosen == Some(index) {
                let area = [frame.width, top - line, width - 2.0 * frame.width, line];
                let _ = writeln!(commands, "0.6 0.76 0.85 rg {} re f", numbers(&area));
            }
            pieces.push((shown.clone(), [start(shown, size), top - ascent * size]));
        }
    } else if !is_choice && flags & MULTILINE != 0 {
        let lines = if size == 0.0 {
            size = 12.0;
            loop {
                let lines = wrap(value, size, room[0]);
                if size <= 4.0 || lines.len() as f32 * size * LINE_HEIGHT <= room[1] {
                    break lines;
                }
                size -= 0.5;
            }
        } else {
            wrap(value, size, room[0])
        };
        for (index, line) in lines.into_iter().enumerate() {
            let baseline = height - space - (index as f32 * LINE_HEIGHT + ascent) * size;
            let left = start(&line, size);
            pieces.push((line, [left, baseline]));
        }
    } else {
        let options = if is_choice { options(output, widget) } else { Vec::new() };
        let shown = options.into_iter().find(|(kept, _)| kept == value);
        let text = shown.map_or(value.to_owned(), |(_, shown)| shown).replace('\n', " ");
        let cells = get(b"MaxLen").filter(|count| flags & COMB != 0 && *count > 0);
        if size == 0.0 {
            size = (room[1] / LINE_HEIGHT).min(room[0] / line_width(&text, 1.0).max(0.01));
            if let Some(count) = cells {
                size = size.min(width / count as f32);
            }
            size = size.max(4.0);
        }
        let baseline = (height - (ascent - descent) * size) / 2.0 - descent * size;
        match cells {
            Some(count) => {
                let cell = width / count as f32;
                for (index, letter) in text.chars().enumerate() {
                    let letter = letter.to_string();
                    let middle = (index as f32 + 0.5) * cell;
                    let left = middle - line_width(&letter, size) / 2.0;
                    pieces.push((letter, [left, baseline]));
                }
            }
            None => {
                let left = start(&text, size).max(space);
                pieces.push((text, [left, baseline]));
            }
        }
    }
    let _ = writeln!(commands, "BT {} /F {} Tf", style.color, number(size));
    for (text, place) in pieces {
        let glyphs = marks.glyphs(&text);
        let _ = writeln!(commands, "1 0 0 1 {} Tm <{glyphs}> Tj", numbers(&place));
    }
    commands.push_str("ET Q EMC\n");
    Some(form_object(width, height, frame.quarter_turns, commands, Some(marks.font())))
}

/// Breaks a text into lines that are not wider than this, between words if possible.
fn wrap(text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_inclusive(' ') {
            let fits = |line: &str| line_width(line.trim_end(), size) <= width;
            if !line.is_empty() && !fits(&format!("{line}{word}")) {
                lines.push(std::mem::take(&mut line));
            }
            for letter in word.chars() {
                line.push(letter);
                if !fits(&line) && line.chars().count() > 1 {
                    line.pop();
                    lines.push(std::mem::replace(&mut line, letter.to_string()));
                }
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_lines_between_words() {
        let width = line_width("uno dos", 10.0) + 0.1;
        assert_eq!(wrap("uno dos tres\n\ncuatro", 10.0, width), ["uno dos ", "tres", "", "cuatro"]);
        let long = wrap("supercalifragilístico", 10.0, width);
        assert!(long.len() > 1);
        assert_eq!(long.concat(), "supercalifragilístico");
        assert_eq!(wrap("", 10.0, width), [""]);
    }
}
