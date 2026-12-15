use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedLine {
    pub start: usize,
    pub end: usize,
    pub ends_paragraph: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeAction {
    Updated,
    AdvanceParagraph,
    Noop,
}

#[derive(Debug, Clone)]
pub struct ParagraphTyper {
    pub chars: Vec<char>,
    pub cursor: usize,
    pub mistakes: BTreeSet<usize>,
}

impl ParagraphTyper {
    pub fn new(text: &str, initial_cursor: usize) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let cursor = initial_cursor.min(chars.len());
        Self {
            chars,
            cursor,
            mistakes: BTreeSet::new(),
        }
    }

    pub fn is_at_end(&self) -> bool {
        self.cursor >= self.chars.len()
    }

    pub fn type_char(&mut self, ch: char) -> TypeAction {
        if self.cursor >= self.chars.len() {
            return TypeAction::Noop;
        }
        let expected = self.chars[self.cursor];
        // The text determines when a word ends, even if the space was mistyped.
        if expected.is_whitespace() {
            self.mistakes.clear();
        } else if ch != expected && !ch.to_lowercase().eq(expected.to_lowercase()) {
            self.mistakes.insert(self.cursor);
        }
        self.cursor += 1;
        TypeAction::Updated
    }

    pub fn press_enter(&mut self) -> TypeAction {
        if self.is_at_end() {
            self.mistakes.clear();
            TypeAction::AdvanceParagraph
        } else {
            TypeAction::Noop
        }
    }

    pub fn backspace(&mut self) -> TypeAction {
        if self.cursor == 0 {
            return TypeAction::Noop;
        }
        self.cursor -= 1;
        self.mistakes.remove(&self.cursor);
        TypeAction::Updated
    }

    pub fn delete_word(&mut self) -> TypeAction {
        if self.cursor == 0 {
            return TypeAction::Noop;
        }
        // Skip trailing spaces before cursor, then delete back to previous space
        while self.cursor > 0 && self.chars[self.cursor - 1] == ' ' {
            self.cursor -= 1;
            self.mistakes.remove(&self.cursor);
        }
        while self.cursor > 0 && self.chars[self.cursor - 1] != ' ' {
            self.cursor -= 1;
            self.mistakes.remove(&self.cursor);
        }
        TypeAction::Updated
    }

    pub fn reset(&mut self) -> TypeAction {
        if self.cursor == 0 && self.mistakes.is_empty() {
            return TypeAction::Noop;
        }
        self.cursor = 0;
        self.mistakes.clear();
        TypeAction::Updated
    }
}

/// Wraps a paragraph's characters into lines of at most `max_width` columns
/// without dropping spaces, so every character index maps cleanly to one cell.
pub fn wrap_paragraph(chars: &[char], max_width: usize) -> Vec<WrappedLine> {
    let width = max_width.max(8);
    if chars.is_empty() {
        return vec![WrappedLine {
            start: 0,
            end: 0,
            ends_paragraph: true,
        }];
    }

    // Break into word tokens that include their following spaces.
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        while i < chars.len() && chars[i] != ' ' {
            i += 1;
        }
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        tokens.push((start, i));
    }

    let mut lines: Vec<WrappedLine> = Vec::new();
    let mut line_start = 0;
    let mut line_end = 0;

    for (tok_start, tok_end) in tokens {
        let tok_len = tok_end - tok_start;
        let cur_len = line_end - line_start;

        // Visible length without trailing space when checking fit at right margin
        let tok_nonspace_len = chars[tok_start..tok_end]
            .iter()
            .rev()
            .skip_while(|&&c| c == ' ')
            .count();

        if cur_len == 0 {
            if tok_len <= width {
                line_start = tok_start;
                line_end = tok_end;
            } else {
                // Hard-wrap an exceptionally long single word
                let mut pos = tok_start;
                while pos < tok_end {
                    let next = (pos + width).min(tok_end);
                    if next < tok_end {
                        lines.push(WrappedLine {
                            start: pos,
                            end: next,
                            ends_paragraph: false,
                        });
                        pos = next;
                    } else {
                        line_start = pos;
                        line_end = next;
                        pos = next;
                    }
                }
            }
        } else if cur_len + tok_nonspace_len <= width {
            line_end = tok_end;
        } else {
            lines.push(WrappedLine {
                start: line_start,
                end: line_end,
                ends_paragraph: false,
            });
            if tok_len <= width {
                line_start = tok_start;
                line_end = tok_end;
            } else {
                let mut pos = tok_start;
                while pos < tok_end {
                    let next = (pos + width).min(tok_end);
                    if next < tok_end {
                        lines.push(WrappedLine {
                            start: pos,
                            end: next,
                            ends_paragraph: false,
                        });
                        pos = next;
                    } else {
                        line_start = pos;
                        line_end = next;
                        pos = next;
                    }
                }
            }
        }
    }

    if line_end > line_start || lines.is_empty() {
        lines.push(WrappedLine {
            start: line_start,
            end: line_end,
            ends_paragraph: true,
        });
    } else if let Some(last) = lines.last_mut() {
        last.ends_paragraph = true;
    }

    lines
}

pub fn find_cursor_line(lines: &[WrappedLine], cursor: usize) -> usize {
    for (idx, line) in lines.iter().enumerate() {
        if cursor >= line.start && cursor < line.end {
            return idx;
        }
        if line.ends_paragraph && cursor == line.end {
            return idx;
        }
    }
    lines.len().saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_preserves_every_char_and_spaces() {
        let text = "From my grandfather Verus I learned good morals and the government of my temper.";
        let chars: Vec<char> = text.chars().collect();
        let lines = wrap_paragraph(&chars, 30);

        let mut reconstructed = String::new();
        for (idx, l) in lines.iter().enumerate() {
            if idx + 1 < lines.len() {
                assert!(!l.ends_paragraph);
                assert_eq!(l.end, lines[idx + 1].start);
            } else {
                assert!(l.ends_paragraph);
                assert_eq!(l.end, chars.len());
            }
            for &c in &chars[l.start..l.end] {
                reconstructed.push(c);
            }
        }
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn typing_and_backspace_and_enter_work() {
        let mut t = ParagraphTyper::new("hi!", 0);
        assert_eq!(t.type_char('h'), TypeAction::Updated);
        assert_eq!(t.type_char('x'), TypeAction::Updated);
        assert!(t.mistakes.contains(&1));
        assert_eq!(t.backspace(), TypeAction::Updated);
        assert!(!t.mistakes.contains(&1));
        assert_eq!(t.type_char('i'), TypeAction::Updated);
        assert_eq!(t.type_char('!'), TypeAction::Updated);
        assert!(t.is_at_end());
        assert_eq!(t.press_enter(), TypeAction::AdvanceParagraph);
    }

    #[test]
    fn mistakes_clear_when_crossing_a_word_boundary() {
        let mut t = ParagraphTyper::new("one, two", 0);
        for ch in "oxe!".chars() {
            t.type_char(ch);
        }
        assert_eq!(t.mistakes, BTreeSet::from([1, 3]));
        t.type_char(' ');
        assert_eq!(t.cursor, 5);
        assert!(t.mistakes.is_empty());

        t.backspace();
        assert!(t.mistakes.is_empty());
        t.type_char(' ');
        t.type_char('x');
        assert_eq!(t.mistakes, BTreeSet::from([5]));
    }

    #[test]
    fn mistyped_spaces_follow_the_source_text() {
        let mut t = ParagraphTyper::new("hi there", 0);
        t.type_char('h');
        t.type_char(' ');
        assert!(t.mistakes.contains(&1));
        t.type_char('x');
        assert!(t.mistakes.is_empty());
    }

    #[test]
    fn enter_only_clears_the_last_word_at_paragraph_end() {
        let mut t = ParagraphTyper::new("hi", 0);
        t.type_char('x');
        assert_eq!(t.press_enter(), TypeAction::Noop);
        assert!(t.mistakes.contains(&0));
        t.type_char('i');
        assert_eq!(t.press_enter(), TypeAction::AdvanceParagraph);
        assert!(t.mistakes.is_empty());
    }

    #[test]
    fn typing_is_case_insensitive() {
        let mut t = ParagraphTyper::new("From", 0);
        assert_eq!(t.type_char('f'), TypeAction::Updated);
        assert_eq!(t.type_char('R'), TypeAction::Updated);
        assert_eq!(t.type_char('o'), TypeAction::Updated);
        assert_eq!(t.type_char('x'), TypeAction::Updated);
        assert!(!t.mistakes.contains(&0));
        assert!(!t.mistakes.contains(&1));
        assert!(!t.mistakes.contains(&2));
        assert!(t.mistakes.contains(&3));
    }
}
