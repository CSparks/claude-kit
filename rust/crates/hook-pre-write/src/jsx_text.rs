//! The rendered text of JSX is copy, not code (hooks/lib/jsx-text.mjs): every text child is blanked, newlines and
//! length kept. An element that never closes, or a `<` that opens none, is left whole.

use std::collections::HashSet;

const BEFORE_ELEMENT: &str = "(,=:?&|{[;>";
const WORD_BEFORE_ELEMENT: [&str; 4] = ["return", "default", "yield", "else"];
/// Elements and template strings inside one another; a deeper element is left whole.
const MAX_DEPTH: usize = 200;

struct Walk {
    src: Vec<char>,
    ranges: Vec<(usize, usize)>,
    /// Where a `<` was read as an element and none closed: each is read once.
    unclosed: HashSet<usize>,
    depth: usize,
}

impl Walk {
    fn at(&self, i: usize) -> char {
        self.src.get(i).copied().unwrap_or('\0')
    }

    fn find(&self, from: usize, wanted: char) -> Option<usize> {
        (from..self.src.len()).find(|&i| self.src[i] == wanted)
    }

    fn skip_block_comment(&self, i: usize) -> usize {
        (i + 2..self.src.len()).find(|&k| self.src[k] == '*' && self.at(k + 1) == '/').map_or(self.src.len(), |k| k + 2)
    }

    fn skip_string(&mut self, i: usize) -> usize {
        let quote = self.at(i);
        let mut j = i + 1;
        while j < self.src.len() && self.at(j) != quote {
            if self.at(j) == '\\' {
                j += 2;
            } else if quote == '`' && self.at(j) == '$' && self.at(j + 1) == '{' && self.depth < MAX_DEPTH {
                self.depth += 1;
                j = self.code(j + 2, true);
                self.depth -= 1;
            } else {
                j += 1;
            }
        }
        j + 1
    }

    /// Walks code from `i`; `braced`: `i` is just past a `{`, and the index just past its matching `}` is returned.
    fn code(&mut self, mut i: usize, braced: bool) -> usize {
        let mut depth = 0i32;
        let mut prev = '\0';
        let mut word = String::new();
        while i < self.src.len() {
            let c = self.at(i);
            if matches!(c, '"' | '\'' | '`') {
                i = self.skip_string(i);
                prev = c;
                word.clear();
                continue;
            }
            if c == '/' && self.at(i + 1) == '/' {
                i = self.find(i, '\n').unwrap_or(self.src.len());
                continue;
            }
            if c == '/' && self.at(i + 1) == '*' {
                i = self.skip_block_comment(i);
                continue;
            }
            if c == '}' && braced && depth == 0 {
                return i + 1;
            }
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
            } else if c == '<' && self.starts_element(i, prev, &word) {
                let mark = self.ranges.len();
                if let Some(end) = self.element(i) {
                    i = end;
                    prev = ')';
                    word.clear();
                    continue;
                }
                self.ranges.truncate(mark);
            }
            if !c.is_whitespace() {
                prev = c;
            }
            if c.is_ascii_alphabetic() || c == '_' || c == '$' || (!word.is_empty() && c.is_ascii_digit()) {
                word.push(c);
            } else if !c.is_whitespace() {
                word.clear();
            }
            i += 1;
        }
        i
    }

    fn starts_element(&self, i: usize, prev: char, word: &str) -> bool {
        let next = self.at(i + 1);
        (next.is_ascii_alphabetic() || next == '>')
            && (prev == '\0' || BEFORE_ELEMENT.contains(prev) || WORD_BEFORE_ELEMENT.contains(&word))
    }

    /// The index just past the element opening at `i`, `None` when it never closes; its text ranges are noted.
    fn element(&mut self, i: usize) -> Option<usize> {
        if self.depth >= MAX_DEPTH || self.unclosed.contains(&i) {
            return None;
        }
        self.depth += 1;
        let end = self.read_element(i);
        self.depth -= 1;
        if end.is_none() {
            self.unclosed.insert(i);
        }
        end
    }

    fn read_element(&mut self, i: usize) -> Option<usize> {
        let n = self.src.len();
        let mut j = i + 1;
        while j < n && self.at(j) != '>' {
            let c = self.at(j);
            if c == '/' && self.at(j + 1) == '>' {
                return Some(j + 2);
            }
            j = match c {
                '{' => self.code(j + 1, true),
                '"' | '\'' | '`' => self.skip_string(j),
                _ => j + 1,
            };
        }
        if j >= n {
            return None;
        }
        j += 1;
        let mut text_start = j;
        while j < n {
            if self.at(j) == '{' {
                self.ranges.push((text_start, j));
                j = self.code(j + 1, true);
                text_start = j;
            } else if self.at(j) == '<' {
                self.ranges.push((text_start, j));
                if self.at(j + 1) == '/' {
                    return self.find(j, '>').map(|end| end + 1);
                }
                j = self.element(j)?;
                text_start = j;
            } else {
                j += 1;
            }
        }
        None
    }
}

pub fn blank_jsx_text(source: &str) -> String {
    let mut walk = Walk { src: source.chars().collect(), ranges: Vec::new(), unclosed: HashSet::new(), depth: 0 };
    walk.code(0, false);
    let Walk { mut src, ranges, .. } = walk;
    for (from, to) in ranges {
        let to = to.min(src.len());
        for c in src.iter_mut().take(to).skip(from).filter(|c| !matches!(c, '\n' | '\r')) {
            *c = ' ';
        }
    }
    src.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::blank_jsx_text;
    use std::time::{Duration, Instant};

    /// Longer than any file takes, short of the gate's limit.
    const AT_ONCE: Duration = Duration::from_secs(2);

    #[test]
    fn a_file_of_generic_arrows_is_read_at_once() {
        let source = "function f() { const g = <T,>(v: T) => v; return g({}); }\n".repeat(400);
        let started = Instant::now();
        assert_eq!(blank_jsx_text(&source), source);
        assert!(started.elapsed() < AT_ONCE, "{:?}", started.elapsed());
    }

    #[test]
    fn a_deep_nesting_ends_and_an_ordinary_one_is_blanked() {
        for deep in ["<a>".repeat(2_000), "`${".repeat(2_000), "<a b={".repeat(2_000)] {
            assert_eq!(blank_jsx_text(&deep), deep);
        }
        let nested = format!("x = {}text{};", "<a>".repeat(60), "</a>".repeat(60));
        assert_eq!(blank_jsx_text(&nested), nested.replace("text", "    "));
    }
}
