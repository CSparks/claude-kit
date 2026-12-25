//! The pure half of move-lines: split a file's text into lines, carve line ranges out of it for named destinations, and
//! prove the carve verbatim.

use kit_base::jstext::{cmp_utf16, trim};

/// The lines without their break, the break (`\r\n` when the first one is), and whether the text ends with one.
#[derive(Debug, PartialEq, Eq)]
pub struct SplitText<'a> {
    pub lines: Vec<&'a str>,
    pub eol: &'static str,
    pub trailing: bool,
}

pub fn split_lines(text: &str) -> SplitText<'_> {
    let eol = match text.find('\n') {
        Some(at) if at > 0 && text.as_bytes()[at - 1] == b'\r' => "\r\n",
        _ => "\n",
    };
    let trailing = text.ends_with('\n');
    let mut lines: Vec<&str> = Vec::new();
    if !text.is_empty() {
        let mut parts = text.split('\n').peekable();
        while let Some(part) = parts.next() {
            // A `\r` belongs to the break only when a `\n` follows it.
            lines.push(if parts.peek().is_some() { part.strip_suffix('\r').unwrap_or(part) } else { part });
        }
    }
    if trailing {
        lines.pop();
    }
    SplitText { lines, eol, trailing }
}

pub fn join_lines<S: std::borrow::Borrow<str>>(lines: &[S], eol: &str, trailing: bool) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join(eol);
    if trailing {
        out.push_str(eol);
    }
    out
}

/// `1-10,20,30-35` as 1-based inclusive ranges; the error is the message move-lines prints.
pub fn parse_ranges(text: &str) -> Result<Vec<(u64, u64)>, String> {
    text.split(',').map(parse_range).collect()
}

fn parse_range(part: &str) -> Result<(u64, u64), String> {
    let bare = trim(part);
    let (from, to) = bare.split_once('-').map_or((bare, None), |(from, to)| (from, Some(to)));
    let number = |digits: &str| {
        let all = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        // A number too large to hold is past the end of any file.
        all.then(|| digits.parse::<u64>().unwrap_or(u64::MAX))
    };
    let parsed = number(from).and_then(|from| Some((from, to.map_or(Some(from), number)?)));
    let Some((from, to)) = parsed else {
        return Err(format!("bad line range '{part}': use N or N-M, comma separated"));
    };
    if from < 1 || to < from {
        return Err(format!("bad line range '{part}': lines count from 1 and the end is not before the start"));
    }
    Ok((from, to))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveSpec {
    pub ranges: Vec<(u64, u64)>,
    pub dest: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Moves<'a> {
    pub kept: Vec<&'a str>,
    /// Each destination once, in the order first named.
    pub moved: Vec<(String, Vec<&'a str>)>,
}

/// Ranges stay in the order given and may not overlap or leave the file.
pub fn plan_moves<'a>(lines: &[&'a str], specs: &[MoveSpec]) -> Result<Moves<'a>, String> {
    let mut taken = vec![false; lines.len()];
    let mut moved: Vec<(String, Vec<&'a str>)> = Vec::new();
    for MoveSpec { ranges, dest } in specs {
        let into = match moved.iter().position(|(d, _)| d == dest) {
            Some(at) => at,
            None => {
                moved.push((dest.clone(), Vec::new()));
                moved.len() - 1
            }
        };
        for &(from, to) in ranges {
            if to > lines.len() as u64 {
                return Err(format!("range {from}-{to} leaves the file ({} lines)", lines.len()));
            }
            for n in from..=to {
                let at = (n - 1) as usize;
                if taken[at] {
                    return Err(format!("line {n} is in two ranges"));
                }
                taken[at] = true;
                moved[into].1.push(lines[at]);
            }
        }
    }
    let kept = lines.iter().zip(&taken).filter(|(_, taken)| !**taken).map(|(line, _)| *line).collect();
    Ok(Moves { kept, moved })
}

/// Every line whose count differs between the two lists, `+line` or `-line`; empty proves a verbatim move.
pub fn sorted_diff<S: AsRef<str>>(before: &[S], after: &[S]) -> Vec<String> {
    let sorted = |list: &[S]| {
        let mut list: Vec<String> = list.iter().map(|s| s.as_ref().to_string()).collect();
        list.sort_by(|a, b| cmp_utf16(a, b));
        list
    };
    let (a, b) = (sorted(before), sorted(after));
    let mut diff = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if j >= b.len() || (i < a.len() && cmp_utf16(&a[i], &b[j]).is_lt()) {
            diff.push(format!("-{}", a[i]));
            i += 1;
        } else if i >= a.len() || cmp_utf16(&b[j], &a[i]).is_lt() {
            diff.push(format!("+{}", b[j]));
            j += 1;
        } else {
            i += 1;
            j += 1;
        }
    }
    diff
}
