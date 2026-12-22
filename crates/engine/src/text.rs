use std::ops::Range;

use crate::Rect;

/// A piece of text drawn at one place, usually one character.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub text: String,
    pub rect: Rect,
}

/// The text of a page, prepared for searching and selecting.
pub struct PageText {
    glyphs: Vec<Glyph>,
    /// The folded text, with the index of the glyph behind each character. Spaces that the page
    /// only implies by leaving a gap have no glyph.
    chars: Vec<(char, Option<usize>)>,
}

impl PageText {
    /// Takes the glyphs in the order in which the page draws them.
    pub fn new(glyphs: Vec<Glyph>) -> Self {
        let mut chars: Vec<(char, Option<usize>)> = Vec::new();
        for (index, glyph) in glyphs.iter().enumerate() {
            let gap = index > 0 && is_gap(glyphs[index - 1].rect, glyph.rect);
            if gap {
                push_space(&mut chars, None);
            }
            for char in glyph.text.chars() {
                if char.is_whitespace() {
                    push_space(&mut chars, Some(index));
                } else {
                    chars.extend(fold(char).map(|char| (char, Some(index))));
                }
            }
        }
        Self { glyphs, chars }
    }

    /// Finds `query`, ignoring case, accents and the amount of white space. Each match has one
    /// rectangle per line of text it covers.
    pub fn find(&self, query: &str) -> Vec<Vec<Rect>> {
        let query: Vec<char> =
            query.split_whitespace().collect::<Vec<_>>().join(" ").chars().flat_map(fold).collect();
        if query.is_empty() {
            return Vec::new();
        }

        let mut matches = Vec::new();
        let mut start = 0;
        while start + query.len() <= self.chars.len() {
            let candidate = &self.chars[start..start + query.len()];
            if candidate.iter().map(|(char, _)| char).eq(&query) {
                let glyphs = candidate.iter().filter_map(|(_, index)| *index);
                matches.push(self.line_rects(glyphs));
                start += query.len();
            } else {
                start += 1;
            }
        }
        matches
    }

    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// The glyph at a point of the page.
    pub fn glyph_at(&self, x: f32, y: f32) -> Option<usize> {
        self.glyphs.iter().position(|Glyph { rect, .. }| {
            (rect.left..rect.right).contains(&x) && (rect.top..rect.bottom).contains(&y)
        })
    }

    /// The place between two glyphs that is nearest to a point, as the index of the second one.
    /// Points beside a line belong to that line.
    pub fn boundary_at(&self, x: f32, y: f32) -> usize {
        let distance = |value: f32, start: f32, end: f32| (start - value).max(value - end).max(0.0);
        let nearest = self.glyphs.iter().enumerate().min_by(|(_, a), (_, b)| {
            let key = |Rect { left, top, right, bottom }: Rect| {
                (distance(y, top, bottom), distance(x, left, right))
            };
            let (a, b) = (key(a.rect), key(b.rect));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        match nearest {
            Some((index, glyph)) if x < (glyph.rect.left + glyph.rect.right) / 2.0 => index,
            Some((index, _)) => index + 1,
            None => 0,
        }
    }

    /// The glyphs of the word that contains a glyph.
    pub fn word_at(&self, index: usize) -> Range<usize> {
        let in_word = |index: usize| self.glyphs[index].text.chars().any(char::is_alphanumeric);
        if !in_word(index) {
            return index..index + 1;
        }
        let joined = |second: usize| {
            in_word(second - 1) && in_word(second) && self.separator_before(second).is_none()
        };
        let start = (1..=index).rev().take_while(|&second| joined(second)).last();
        let end = (index + 1..self.glyphs.len()).take_while(|&second| joined(second)).last();
        start.map_or(index, |second| second - 1)..end.unwrap_or(index) + 1
    }

    /// The text of some glyphs, with the spaces and line breaks that the page implies.
    pub fn text(&self, range: Range<usize>) -> String {
        let mut text = String::new();
        for index in range.clone() {
            if index > range.start
                && let Some(separator) = self.separator_before(index)
            {
                if separator == '\n' {
                    text.truncate(text.trim_end_matches(' ').len());
                }
                text.push(separator);
            }
            text.push_str(&self.glyphs[index].text);
        }
        text
    }

    /// One rectangle for each line of text that some glyphs cover.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        self.line_rects(range)
    }

    /// What a reader sees between a glyph and the previous one, if the page has no character for it.
    fn separator_before(&self, index: usize) -> Option<char> {
        let (previous, next) = (&self.glyphs[index - 1], &self.glyphs[index]);
        if !same_line(previous.rect, next.rect) {
            return Some('\n');
        }
        let has_space = previous.text.ends_with(char::is_whitespace)
            || next.text.starts_with(char::is_whitespace);
        (!has_space && is_gap(previous.rect, next.rect)).then_some(' ')
    }

    fn line_rects(&self, glyphs: impl Iterator<Item = usize>) -> Vec<Rect> {
        let mut lines: Vec<Rect> = Vec::new();
        for index in glyphs {
            let rect = self.glyphs[index].rect;
            match lines.last_mut() {
                Some(line) if same_line(*line, rect) => *line = line.union(rect),
                _ => lines.push(rect),
            }
        }
        lines
    }
}

fn push_space(chars: &mut Vec<(char, Option<usize>)>, glyph: Option<usize>) {
    if chars.last().is_some_and(|(char, _)| *char != ' ') {
        chars.push((' ', glyph));
    }
}

fn same_line(a: Rect, b: Rect) -> bool {
    let overlap = a.bottom.min(b.bottom) - a.top.max(b.top);
    overlap > 0.5 * a.height().min(b.height())
}

/// Whether two glyphs drawn one after the other belong to different words.
fn is_gap(previous: Rect, next: Rect) -> bool {
    let size = previous.height().min(next.height());
    !same_line(previous, next)
        || next.left - previous.right > 0.15 * size
        || next.left < previous.left - size
}

/// Lowercases a character and removes the accents used in Western European languages.
fn fold(char: char) -> impl Iterator<Item = char> {
    char.to_lowercase().filter_map(|char| match char {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => Some('a'),
        'è' | 'é' | 'ê' | 'ë' => Some('e'),
        'ì' | 'í' | 'î' | 'ï' => Some('i'),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => Some('o'),
        'ù' | 'ú' | 'û' | 'ü' => Some('u'),
        'ç' => Some('c'),
        'ñ' => Some('n'),
        // Combining accents, and hyphens that only mark where a word may be broken.
        '\u{300}'..='\u{36f}' | '\u{ad}' => None,
        char => Some(char),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lays out text on lines 12 points high, 6 points per character. `_` leaves an empty gap.
    fn page(text: &str) -> PageText {
        let mut glyphs = Vec::new();
        for (row, line) in text.lines().enumerate() {
            for (column, char) in line.chars().enumerate() {
                if char != '_' {
                    let (left, top) = (column as f32 * 6.0, row as f32 * 14.0);
                    glyphs.push(Glyph {
                        text: char.to_string(),
                        rect: Rect { left, top, right: left + 6.0, bottom: top + 12.0 },
                    });
                }
            }
        }
        PageText::new(glyphs)
    }

    #[test]
    fn ignores_case_and_accents() {
        let page = page("Un CAMIÓN y otro camion");
        assert_eq!(page.find("camión").len(), 2);
        assert_eq!(page.find("Camion").len(), 2);
    }

    #[test]
    fn finds_words_separated_by_a_gap() {
        assert_eq!(page("hola_mundo").find("hola  mundo").len(), 1);
        assert!(page("hola_mundo").find("holamundo").is_empty());
    }

    #[test]
    fn gives_one_rectangle_per_line() {
        let matches = page("uno dos\ntres").find("dos tres");
        assert_eq!(
            matches,
            [[
                Rect { left: 24.0, top: 0.0, right: 42.0, bottom: 12.0 },
                Rect { left: 0.0, top: 14.0, right: 24.0, bottom: 26.0 },
            ]]
        );
    }

    #[test]
    fn copies_text_with_its_spaces_and_lines() {
        let page = page("uno_dos \ntres");
        assert_eq!(page.text(0..page.glyph_count()), "uno dos\ntres");
        assert_eq!(page.text(1..4), "no d");
        assert_eq!(page.text(3..3), "");
    }

    #[test]
    fn finds_the_boundary_nearest_to_a_point() {
        let page = page("abc\ndef");
        assert_eq!(page.boundary_at(7.0, 5.0), 1);
        assert_eq!(page.boundary_at(11.0, 5.0), 2);
        // Beside, above and below the text.
        assert_eq!(page.boundary_at(500.0, 5.0), 3);
        assert_eq!(page.boundary_at(-9.0, 20.0), 3);
        assert_eq!(page.boundary_at(0.0, -50.0), 0);
        assert_eq!(page.boundary_at(500.0, 500.0), 6);
        assert_eq!(PageText::new(Vec::new()).boundary_at(1.0, 1.0), 0);
    }

    #[test]
    fn finds_words() {
        let page = page("el año, sí_no");
        let word = |index| page.text(page.word_at(index));
        assert_eq!(word(0), "el");
        assert_eq!(word(4), "año");
        assert_eq!(word(6), ",");
        assert_eq!(word(9), "sí");
        assert_eq!(word(11), "no");
    }

    #[test]
    fn finds_nothing_for_a_blank_query() {
        assert!(page("a b").find("  ").is_empty());
        assert!(page("").find("a").is_empty());
    }
}
