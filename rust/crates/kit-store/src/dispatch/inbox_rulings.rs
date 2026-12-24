//! Maintainer rulings resting in the inbox (hooks/lib/inbox-rulings.mjs). A note is promoted once it leaves `.ai/inbox/`.

use std::fs;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use regex::Regex;

use super::{len16, slice16, JS_SPACE};

pub const PROMOTE_COMMAND: &str = "t decide --file <draft.md> --from <inbox id>";

const SPEECH_REACH: usize = 80;
const DATE_REACH: usize = 12;
const MIN_QUOTE_WORDS: usize = 5;
const TICKET_TYPES: [&str; 4] = ["bug", "feature", "task", "process-failure"];
/// The `lineMax` a caller of [`ruling_lines`] gets by default.
pub const LINE_MAX: usize = 100;

struct Patterns {
    explicit: Regex,
    verbatim: Regex,
    maintainer_paragraph: Regex,
    maintainer: Regex,
    said: Regex,
    date_after: Regex,
    quoted: fancy_regex::Regex,
    type_tag: Regex,
    words: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let regex = |p: &str| Regex::new(p).expect("fixed pattern");
    let quoted = format!(r#"(?:^|[{JS_SPACE}(:\[])(?:"([^"]+)"|“([^”]+)”|'([^']+)'(?=[{JS_SPACE}.,;:)\]]|$)|‘([^’]+)’)"#);
    Patterns {
        explicit: regex(r"(?i-u)\b(?:rulings?|ruled|directives?|standing (?:rule|instruction|order))\b"),
        verbatim: regex(r"(?i-u)\bverbatim\b"),
        maintainer_paragraph: regex(r"(?i-u)\*\*Maintainer:\*\*"),
        maintainer: regex(r"(?i-u)\bmaintainer\b"),
        said: regex(r"(?i-u)\b(?:said|says|stated|wants|wanted|asked|told|ruled|rules|insists|directed|wrote)\b"),
        date_after: regex(r"^[^0-9A-Za-z_]*[0-9]{4}-[0-9]{2}-[0-9]{2}"),
        quoted: fancy_regex::Regex::new(&quoted).expect("fixed pattern"),
        type_tag: regex(&format!(r"(?i)^\(([a-z][0-9a-z_-]*)\)[{JS_SPACE}]*")),
        words: regex(&format!("[^{JS_SPACE}]+")),
    }
});

/// Is a speaking verb within reach of the byte offset `at`.
fn speech_near(text: &str, at: usize) -> bool {
    let at = len16(&text[..at]);
    PATTERNS.said.is_match(&slice16(text, at.saturating_sub(SPEECH_REACH), at + SPEECH_REACH))
}

fn names_speaker(text: &str, user: &str) -> bool {
    if PATTERNS.maintainer.find(text).is_some_and(|m| speech_near(text, m.start())) {
        return true;
    }
    if user.is_empty() || user.to_lowercase() == "user" {
        return false;
    }
    let Ok(name) = Regex::new(&format!(r"(?i)(?-u:\b){}(?-u:\b)", regex::escape(user))) else {
        return false;
    };
    let found = name.find_iter(text).any(|m| {
        let end = len16(&text[..m.end()]);
        speech_near(text, m.start()) || PATTERNS.date_after.is_match(&slice16(text, end, end + DATE_REACH))
    });
    found
}

/// `(utf16 offset, quoted text)` of every quotation.
fn quotations(text: &str) -> Vec<(usize, String)> {
    PATTERNS
        .quoted
        .captures_iter(text)
        .map_while(Result::ok)
        .filter_map(|c| {
            let at = len16(&text[..c.get(0)?.start()]);
            let quote = (1..c.len()).find_map(|i| c.get(i))?;
            Some((at, quote.as_str().to_string()))
        })
        .collect()
}

fn quotes_a_sentence(text: &str) -> bool {
    quotations(text).iter().any(|(_, q)| PATTERNS.words.find_iter(q).count() >= MIN_QUOTE_WORDS)
}

/// The word verbatim marks his words only beside a quote of them or an attribution.
fn verbatim_quote(text: &str, user: &str) -> bool {
    let Some(found) = PATTERNS.verbatim.find(text) else {
        return false;
    };
    let at = len16(&text[..found.start()]);
    quotations(text).iter().any(|(index, _)| *index >= at && *index <= at + SPEECH_REACH) || names_speaker(text, user)
}

fn maintainer_words(text: &str, user: &str) -> bool {
    PATTERNS.maintainer_paragraph.is_match(text) || verbatim_quote(text, user)
}

/// Does the capture quote the maintainer. A ticket-type capture needs his verbatim words.
pub fn is_ruling(text: &str, user: &str) -> bool {
    let body = jstext::trim(text);
    let kind = PATTERNS.type_tag.captures(body).map(|c| c[1].to_lowercase());
    let prose = PATTERNS.type_tag.replace(body, "");
    if kind.is_some_and(|k| TICKET_TYPES.contains(&k.as_str())) {
        return maintainer_words(&prose, user);
    }
    PATTERNS.explicit.is_match(&prose) || maintainer_words(&prose, user) || names_speaker(&prose, user) || quotes_a_sentence(&prose)
}

/// An inbox note that quotes the maintainer and waits for promotion.
#[derive(Clone, Debug, PartialEq)]
pub struct Ruling {
    pub id: String,
    pub file: String,
    /// Age in days, None when unknown.
    pub days: Option<f64>,
    pub age: String,
    pub title: String,
    /// The capture time of the file name, NaN when it names none.
    pub captured_ms: f64,
    pub written_ms: f64,
}

fn inbox_dir(root: &str) -> String {
    jspath::join(Style::native(), &[root, ".ai", "inbox"])
}

fn is_note(name: &str) -> bool {
    name.ends_with(".md") && !name.get(..6).is_some_and(|head| head.eq_ignore_ascii_case("README"))
}

/// Every un-triaged note file name in the inbox.
pub fn pending_notes(root: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(inbox_dir(root)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| is_note(n)).collect();
    names.sort();
    names
}

/// The top-level inbox notes quoting the maintainer, oldest first.
pub fn unpromoted_rulings(root: &str, now_ms: i64, user: &str) -> Vec<Ruling> {
    todo!()
}

/// File names for ids, stems or unique prefixes; an unknown or ambiguous ref is an error.
pub fn resolve_inbox_notes(root: &str, refs: &[String]) -> Result<Vec<String>, String> {
    let dir = inbox_dir(root);
    let files = pending_notes(root);
    let resolve = |reference: &String| {
        let want = jstext::trim(reference);
        let want = want.strip_suffix(".md").unwrap_or(want);
        let exact = format!("{want}.md");
        if files.contains(&exact) {
            return Ok(exact);
        }
        let prefixed: Vec<&str> = files.iter().filter(|f| f.starts_with(want)).map(String::as_str).collect();
        match prefixed.as_slice() {
            [only] => Ok(only.to_string()),
            [] => Err(format!("no inbox note '{want}' in {dir}")),
            _ => Err(format!("inbox note '{want}' is ambiguous: {}", prefixed.join(", "))),
        }
    };
    refs.iter().map(resolve).collect()
}

/// One line per ruling up to `limit`, then `+N more`.
pub fn ruling_lines(rulings: &[Ruling], limit: usize, line_max: usize) -> Vec<String> {
    let mut lines: Vec<String> = rulings.iter().take(limit).map(|r| format!("  {}  {}  {}", r.id, r.age, slice16(&r.title, 0, line_max))).collect();
    if rulings.len() > limit {
        lines.push(format!("  +{} more: q inbox", rulings.len() - limit));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rulings_are_told_from_reports() {
        assert!(is_ruling("a ruling on roads", "Chris"));
        assert!(is_ruling("the maintainer said no worktrees", "Chris"));
        assert!(is_ruling("Chris 2026-08-05 roads", "Chris"));
        assert!(is_ruling("he typed \"never do that thing again\"", "Chris"));
        assert!(!is_ruling("moved the helper verbatim to another file", "Chris"));
        assert!(!is_ruling("(bug) the gate printed \"a long error message it quoted\"", "Chris"));
        assert!(is_ruling("(bug) verbatim: \"fix it\"", "Chris"));
        assert!(is_ruling("(task) x\n**Maintainer:** do it", "Chris"));
        assert!(!is_ruling("plain note", "user"));
    }

    #[test]
    fn lines_are_limited_and_counted() {
        let ruling = |id: &str| Ruling { id: id.into(), file: String::new(), days: None, age: "2d".into(), title: "abcdef".into(), captured_ms: 0.0, written_ms: 0.0 };
        assert_eq!(ruling_lines(&[ruling("a"), ruling("b")], 1, 3), ["  a  2d  abc", "  +1 more: q inbox"]);
    }
}
