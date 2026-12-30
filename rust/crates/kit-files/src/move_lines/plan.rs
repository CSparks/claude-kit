//! The part of `move-lines` that touches no file: a text as its lines, the lines each destination takes, and the proof that
//! none was lost or changed. Lines are bytes, so a file that is no UTF-8 moves unharmed.

const LF: &[u8] = b"\n";
const CRLF: &[u8] = b"\r\n";

pub type Line<'a> = &'a [u8];

#[derive(Debug, PartialEq, Eq)]
pub struct Text<'a> {
    /// Without their line ends.
    pub lines: Vec<Line<'a>>,
    /// The end of the first line, which every written line gets.
    pub end: &'static [u8],
    pub ends_with_break: bool,
}

pub fn split(text: &[u8]) -> Text<'_> {
    let first = text.iter().position(|byte| *byte == b'\n');
    let end = if first.is_some_and(|at| at > 0 && text[at - 1] == b'\r') { CRLF } else { LF };
    let ends_with_break = text.ends_with(LF);
    let mut lines: Vec<Line> = if text.is_empty() { Vec::new() } else { text.split(|byte| *byte == b'\n').collect() };
    if ends_with_break {
        lines.pop();
    }
    // Only a break takes the `\r` before it: the last line without one keeps its own.
    let broken = if ends_with_break { lines.len() } else { lines.len().saturating_sub(1) };
    for line in &mut lines[..broken] {
        *line = line.strip_suffix(b"\r").unwrap_or(line);
    }
    Text { lines, end, ends_with_break }
}

pub fn join(lines: &[Line], end: &[u8], ends_with_break: bool) -> Vec<u8> {
    let mut text = lines.join(end);
    if ends_with_break && !lines.is_empty() {
        text.extend_from_slice(end);
    }
    text
}

/// First and last line, counted from 1.
pub type Range = (usize, usize);

fn number(digits: &str) -> Option<usize> {
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| digits.parse().unwrap_or(usize::MAX))
}

/// `1-10,20,30-35`.
pub fn ranges(text: &str) -> Result<Vec<Range>, String> {
    let range = |part: &str| {
        let given = kit_base::jstext::trim(part);
        let (from, to) = given.split_once('-').map_or((given, given), |ends| ends);
        let (Some(from), Some(to)) = (number(from), number(to)) else {
            return Err(format!("bad line range '{part}': use N or N-M, comma separated"));
        };
        if from < 1 || to < from {
            return Err(format!("bad line range '{part}': lines count from 1 and the end is not before the start"));
        }
        Ok((from, to))
    };
    text.split(',').map(range).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub ranges: Vec<Range>,
    /// The full path of the file that takes the lines.
    pub dest: String,
}

#[derive(Debug)]
pub struct Moves<'a, 's> {
    /// The lines the source keeps.
    pub kept: Vec<Line<'a>>,
    /// Each destination once, with its lines in the order the command line gives them.
    pub moved: Vec<(&'s str, Vec<Line<'a>>)>,
}

pub fn moves<'a, 's>(lines: &[Line<'a>], specs: &'s [Spec]) -> Result<Moves<'a, 's>, String> {
    let mut is_taken = vec![false; lines.len()];
    let mut moved: Vec<(&str, Vec<Line>)> = Vec::new();
    for spec in specs {
        let at = moved.iter().position(|(dest, _)| *dest == spec.dest).unwrap_or_else(|| {
            moved.push((&spec.dest, Vec::new()));
            moved.len() - 1
        });
        for (from, to) in &spec.ranges {
            if *to > lines.len() {
                return Err(format!("range {from}-{to} leaves the file ({} lines)", lines.len()));
            }
            for line in from - 1..*to {
                if std::mem::replace(&mut is_taken[line], true) {
                    return Err(format!("line {} is in two ranges", line + 1));
                }
                moved[at].1.push(lines[line]);
            }
        }
    }
    let kept = lines.iter().zip(&is_taken).filter(|(_, is_taken)| !**is_taken).map(|(line, _)| *line).collect();
    Ok(Moves { kept, moved })
}

/// Every line one list holds more often than the other, as `-line` or `+line`; none for the same lines in another order.
pub fn difference(before: &[Line], after: &[Line]) -> Vec<String> {
    let sorted = |lines: &[Line<'_>]| {
        let mut lines: Vec<Vec<u8>> = lines.iter().map(|line| line.to_vec()).collect();
        lines.sort();
        lines
    };
    let (before, after) = (sorted(before), sorted(after));
    let told = |sign: char, line: &[u8]| format!("{sign}{}", String::from_utf8_lossy(line));
    let (mut left, mut right) = (before.iter().peekable(), after.iter().peekable());
    let mut found = Vec::new();
    loop {
        match (left.peek(), right.peek()) {
            (None, None) => return found,
            (Some(a), Some(b)) if a == b => {
                left.next();
                right.next();
            }
            (Some(a), b) if b.is_none_or(|b| a < b) => {
                found.push(told('-', a));
                left.next();
            }
            (_, b) => {
                found.extend(b.map(|b| told('+', b)));
                right.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &'static str) -> Vec<Line<'static>> {
        text.split(' ').map(str::as_bytes).collect()
    }

    fn spec(ranges: &[Range], dest: &str) -> Spec {
        Spec { ranges: ranges.to_vec(), dest: dest.to_string() }
    }

    #[test]
    fn ranges_are_read_and_refused() {
        assert_eq!(ranges("5, 10-12,20"), Ok(vec![(5, 5), (10, 12), (20, 20)]));
        for bad in ["4-2", "0", "a-b", "", "-3", "3-", "1-2-3", "+1"] {
            assert!(ranges(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_text_is_its_lines_and_their_end() {
        for text in ["a\r\nb\r\nc\r\n", "a\nb", "\n", "", "\n\na\n", "a\r"] {
            let read = split(text.as_bytes());
            assert_eq!(join(&read.lines, read.end, read.ends_with_break), text.as_bytes(), "{text:?}");
        }
        assert_eq!(split(b"a\r\nb\nc").lines, lines("a b c"));
        assert_eq!(split(b"\xff\n\xfe\n").lines, [b"\xff", b"\xfe"]);
    }

    #[test]
    fn lines_move_in_the_order_given_and_the_rest_stays() {
        let (text, specs) = (lines("a b c d e"), [spec(&[(4, 5), (1, 1)], "x"), spec(&[(2, 2)], "y"), spec(&[(3, 3)], "x")]);
        let moves = moves(&text, &specs).unwrap();
        assert_eq!(moves.moved, [("x", lines("d e a c")), ("y", lines("b"))]);
        assert!(moves.kept.is_empty());
    }

    #[test]
    fn a_line_moves_once_and_only_from_the_file() {
        let text = lines("a b c");
        assert_eq!(moves(&text, &[spec(&[(1, 2), (2, 3)], "x")]).unwrap_err(), "line 2 is in two ranges");
        assert_eq!(moves(&text, &[spec(&[(2, 4)], "x")]).unwrap_err(), "range 2-4 leaves the file (3 lines)");
    }

    #[test]
    fn the_difference_names_a_changed_line_and_no_other_order() {
        assert!(difference(&lines("b a a"), &lines("a b a")).is_empty());
        assert_eq!(difference(&lines("a b"), &lines("a c")), ["-b", "+c"]);
        assert_eq!(difference(&lines("a a"), &lines("a")), ["-a"]);
    }
}
