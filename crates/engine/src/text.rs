use crate::Rect;

/// A piece of text drawn at one place, usually one character.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub text: String,
    pub rect: Rect,
}

/// The text of a page, prepared for searching.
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
                matches.push(self.line_rects(candidate));
                start += query.len();
            } else {
                start += 1;
            }
        }
        matches
    }

    fn line_rects(&self, chars: &[(char, Option<usize>)]) -> Vec<Rect> {
        let mut lines: Vec<Rect> = Vec::new();
        for index in chars.iter().filter_map(|(_, index)| *index) {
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
    fn finds_nothing_for_a_blank_query() {
        assert!(page("a b").find("  ").is_empty());
        assert!(page("").find("a").is_empty());
    }
}
