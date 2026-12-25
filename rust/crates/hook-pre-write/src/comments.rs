//! The comment checks (hooks/lib/comment-scan.mjs and comment-gate.mjs): comments say what the code is, never the
//! conversation that produced it. Line numbers are 1-based.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use kit_base::jstext;
use regex::Regex;

use crate::report::Finding;

const RUN_WARN: usize = 6;
const RUN_BLOCK: usize = 20;
const RATIO_WARN: f64 = 0.4;
const RATIO_MIN_LINES: usize = 40;
const SHOWN: usize = 3;
const HIT_UNITS: usize = 100;

const SLASH: &str = "js jsx mjs cjs ts tsx rs go java c cc cpp cxx h hpp cs swift kt php css scss less vue svelte wgsl glsl rhai";
const HASH: &str = "py rb sh bash zsh yaml yml toml pl r";
const DASH: &str = "sql lua hs";
const BLOCK: &str = "js jsx mjs cjs ts tsx rs go java c cc cpp cxx h hpp cs swift kt php css scss less vue svelte sql";

const TICKET: &str = r"(?-u:\b)[A-Z][A-Z0-9]{1,5}-[TDQN][0-9]+(?-u:\b)";
const TICKET_VERBS: &str = "moved|changed|added|removed|replaced|renamed|introduced|fixed|split|merged|dropped|deleted|rewrote|switched|made|turned|converted|extracted|reworked|refactored|broke|reverted|landed|shipped|redesigned";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static LICENSE: LazyLock<Regex> = LazyLock::new(|| rx("(?i)copyright|licen[sc]e|spdx"));
static BLOCK_BODY: LazyLock<Regex> = LazyLock::new(|| rx(r"^\*+\s?|\*/\s*$"));
static BLOCK_OPEN: LazyLock<Regex> = LazyLock::new(|| rx(r"^/\*+!?\s?|\*/\s*$"));
static LINE_MARK: LazyLock<Regex> = LazyLock::new(|| rx(r"^(?://[/!]?|#+|--)\s?"));
static DATE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?-u:\b)20[0-9][0-9]-[0-9][0-9]-[0-9][0-9](?-u:\b)"));
static SPAN_OR_LINK: LazyLock<Regex> = LazyLock::new(|| rx(r"`[^`]*`|\]\([^)]*\)"));
static NAME_BEFORE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?:[/\\_.]|[A-Za-z0-9]-)$"));
static NAME_AFTER: LazyLock<Regex> = LazyLock::new(|| rx(r"^(?:[/\\_]|\.[A-Za-z0-9]{1,6}(?-u:\b)|-[A-Za-z0-9])"));
static VALUE_BEFORE: LazyLock<Regex> =
    LazyLock::new(|| rx("(?i)(?:->|=>|=|(?-u:\\b)returns?|(?-u:\\b)e\\.g\\.,?|(?-u:\\b)for example,?|(?-u:\\b)such as)\\s*[\"'\u{201C}\u{2018}]?$"));
static HISTORY_WORDS: LazyLock<Regex> =
    LazyLock::new(|| rx(&format!(r"(?i)(?-u:\b)(?:{TICKET_VERBS}|changed|tuned|rewritten|measured|updated|as of|since|until)(?-u:\b)")));

/// One source line with its comment markers stripped.
struct Row {
    line: usize,
    is_comment: bool,
    text: String,
    fenced: bool,
}

fn listed(list: &str, ext: &str) -> bool {
    list.split(' ').any(|e| e == ext)
}

fn classify(source: &str, ext: &str) -> Vec<Row> {
    let mut in_block = false;
    let mut rows: Vec<Row> = source
        .split('\n')
        .enumerate()
        .map(|(i, raw)| {
            let t = jstext::trim(raw);
            let row = |is_comment, text: String| Row { line: i + 1, is_comment, text, fenced: false };
            if in_block {
                in_block = !t.contains("*/");
                return row(true, jstext::trim(&BLOCK_BODY.replace_all(t, "")).to_string());
            }
            if listed(BLOCK, ext) && t.starts_with("/*") {
                in_block = !t.contains("*/");
                return row(true, jstext::trim(&BLOCK_OPEN.replace_all(t, "")).to_string());
            }
            let marked = (listed(SLASH, ext) && t.starts_with("//"))
                || (listed(HASH, ext) && t.starts_with('#') && !t.starts_with("#!") && ext != "rs")
                || (listed(DASH, ext) && t.starts_with("--"));
            row(marked, if marked { LINE_MARK.replace(t, "").into_owned() } else { t.to_string() })
        })
        .collect();
    let mut open = false;
    for row in &mut rows {
        if !row.is_comment {
            open = false;
            continue;
        }
        let fence = row.text.starts_with("```");
        row.fenced = open || fence;
        open ^= fence;
    }
    rows
}

/// Consecutive comment lines as `(start, prose lines)`; a licence header is left out.
fn runs(rows: &[Row]) -> Vec<(usize, usize)> {
    rows.chunk_by(|a, b| a.is_comment == b.is_comment)
        .filter(|run| run[0].is_comment)
        .filter(|run| run[0].line != 1 || !LICENSE.is_match(&run.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join("\n")))
        .map(|run| (run[0].line, run.iter().filter(|r| !r.fenced).count()))
        .collect()
}

/// A date used as a stamp: not part of a name, a code span or a link, and not an example value.
fn has_dated_stamp(text: &str) -> bool {
    let plain = SPAN_OR_LINK.replace_all(text, " ");
    DATE.find_iter(&plain).any(|found| {
        let before = &plain[..found.start()];
        if NAME_BEFORE.is_match(before) || NAME_AFTER.is_match(&plain[found.end()..]) {
            return false;
        }
        !(VALUE_BEFORE.is_match(before) && !HISTORY_WORDS.is_match(&plain))
    })
}

enum Telling {
    Stamp,
    Words(Regex),
}

type Narration = Vec<(Telling, &'static str)>;

fn narration_for(alias: &str) -> Arc<Narration> {
    static BY_ALIAS: LazyLock<Mutex<HashMap<String, Arc<Narration>>>> = LazyLock::new(Mutex::default);
    let mut cache = BY_ALIAS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Arc::clone(cache.entry(alias.to_string()).or_insert_with(|| {
        let name = regex::escape(&alias.to_lowercase());
        let who = format!("the maintainer|the user|{name}");
        let words = |pattern: String, why| (Telling::Words(rx(&pattern)), why);
        Arc::new(vec![
            words(
                format!(r"(?-u:\b)(?:since|after|before)\s+{TICKET}|{TICKET}\s+(?:{TICKET_VERBS})(?-u:\b)|(?-u:\b)(?:was|were)(?-u:\b)[^.]{{0,40}}(?-u:\b)(?:in|by|under)\s+{TICKET}"),
                "recounts ticket history (a bare id is the ceiling)",
            ),
            (Telling::Stamp, "dated stamp (history belongs in git)"),
            words(
                format!("(?i)(?-u:\\b)(?:{who})(?-u:\\b)['\u{2019}]?s?\\s+(?:said|says|asked|wants?|wanted|told|decided|noted|reported|prefers?|rule)(?-u:\\b)"),
                "attributes the code to a conversation",
            ),
            words(format!(r"(?i)\((?:{name}|maintainer)(?-u:\b)|(?-u:\b)(?:{name}|maintainer)\s+20[0-9][0-9]|(?-u:\b)per (?:{who})(?-u:\b)"), "maintainer attribution"),
            words("(?i)(?-u:\\b)(?:said|says|asked|told|wrote)\\s*[:,]?\\s*[\"\u{201C}]".to_string(), "quoted discussion"),
            words(r"(?i)(?-u:\b)(?:we|i)\s+(?:discussed|decided|agreed|talked|used to|previously|originally)(?-u:\b)".to_string(), "narrates a decision process"),
            words(r"(?i)(?-u:\b)as (?:discussed|agreed)(?-u:\b)|(?-u:\b)in this (?:session|conversation|chat|thread)(?-u:\b)|(?-u:\b)earlier (?:today|this session)(?-u:\b)".to_string(), "refers to the conversation"),
            words(r"(?i)(?-u:\b)(?:damn|shit|fuck[0-9A-Za-z_]*|crap|wtf)(?-u:\b)".to_string(), "profanity"),
        ])
    }))
}

fn head_units(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().take(HIT_UNITS).collect();
    String::from_utf16_lossy(&units)
}

fn percent(ratio: f64) -> i64 {
    (ratio * 100.0).round() as i64
}

pub struct Scan<'a> {
    pub source: &'a str,
    pub ext: &'a str,
    pub alias: &'a str,
    /// A Write holds the whole file, so the share of comments means something.
    pub whole_file: bool,
}

/// The violations and warnings of the comment checks. `skip(id, line)` is the exclusion test; line 0 asks about the file.
pub fn findings(scan: &Scan, skip: &dyn Fn(&str, usize) -> bool) -> (Vec<Finding>, Vec<Finding>) {
    let (mut violations, mut warnings) = (Vec::new(), Vec::new());
    let rows = classify(scan.source, scan.ext);
    if !skip("comment-length", 0) {
        let runs: Vec<(usize, usize)> = runs(&rows).into_iter().filter(|(start, _)| !skip("comment-length", *start)).collect();
        let shown = |wanted: &dyn Fn(usize) -> bool| -> String {
            runs.iter().filter(|(_, length)| wanted(*length)).take(SHOWN).map(|(start, length)| format!("{start}: {length} lines")).collect::<Vec<_>>().join("\n")
        };
        let hard = shown(&|length| length > RUN_BLOCK);
        let soft = shown(&|length| length > RUN_WARN && length <= RUN_BLOCK);
        if !hard.is_empty() {
            violations.push(Finding::new("comment-length", format!("Comment block over {RUN_BLOCK} lines — a comment only explains what the code does, concisely (KIT-D078); cut what does not:\n{hard}")));
        }
        if !soft.is_empty() {
            warnings.push(Finding::new("comment-length", format!("Long comment block (over {RUN_WARN} lines) — a comment only explains what the code does, concisely (KIT-D078); cut the rest:\n{soft}")));
        }
        if scan.whole_file {
            let counted = rows.iter().filter(|r| !r.text.is_empty() || r.is_comment);
            let (comment, total) = counted.fold((0usize, 0usize), |(c, t), r| (c + usize::from(r.is_comment), t + 1));
            let ratio = if total == 0 { 0.0 } else { comment as f64 / total as f64 };
            if total >= RATIO_MIN_LINES && ratio > RATIO_WARN {
                warnings.push(Finding::new("comment-length", format!("Comments are {}% of this file (over {}%) — a comment only explains what the code does (KIT-D078); rename/extract so the code reads without them.", percent(ratio), percent(RATIO_WARN))));
            }
        }
    }
    if !skip("comment-narration", 0) {
        let narration = narration_for(scan.alias);
        let talk: Vec<String> = rows
            .iter()
            .filter(|r| r.is_comment && !r.text.is_empty())
            .filter_map(|r| {
                let told = narration.iter().find(|(telling, _)| match telling {
                    Telling::Stamp => has_dated_stamp(&r.text),
                    Telling::Words(words) => words.is_match(&r.text),
                })?;
                Some((r.line, told.1, head_units(&r.text)))
            })
            .filter(|(line, _, _)| !skip("comment-narration", *line))
            .take(SHOWN)
            .map(|(line, why, text)| format!("{line}: {why} — {text}"))
            .collect();
        if !talk.is_empty() {
            violations.push(Finding::new("comment-narration", format!("Comments narrate changes or conversation (KIT-D078: a comment only explains what the code does; was/now/used-to, quotes and dates belong in git and the ticket):\n{}", talk.join("\n"))));
        }
    }
    (violations, warnings)
}
