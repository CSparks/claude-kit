//! Maintainer rulings resting in the inbox (hooks/lib/inbox-rulings.mjs). A note is promoted once it leaves `.ai/inbox/`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::stat_cache::mtime_ms;
use kit_base::time::{utc_day, MS_PER_DAY};
use kit_base::Env;
use regex::Regex;

use super::{len16, slice16, JS_SPACE};
use crate::cache::{documents, fronts, project_items, unchanged, Query, Unavailable, Wanted};
use crate::framework_store::keyed_root;
use crate::tickets::id_utils::read_id_config;
use crate::frameworks::q_inbox::age_days;
use crate::tickets::js_text::locale_compare;

pub const PROMOTE_COMMAND: &str = "t decide --file <draft.md> --from <inbox id>";

const HOURS_PER_DAY: f64 = 24.0;
const MS_PER_MIN: f64 = 60_000.0;

static STAMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{4}-[0-9]{2}-[0-9]{2})-([0-9]{2})([0-9]{2})").expect("fixed pattern"));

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

/// Every un-triaged note file name in the inbox, as the database lists it.
pub fn pending_notes(env: &Env, root: &str) -> Result<Vec<String>, Unavailable> {
    let found = project_items(env, &keyed_root(root, env),Query { stores: &["inbox"], ..Query::default() })?;
    let live = found.iter().filter_map(|(item, _)| item.file.strip_prefix("inbox/"));
    Ok(live.filter(|name| !name.contains('/') && is_note(name)).map(str::to_string).collect())
}

fn age_label(days: Option<f64>) -> String {
    match days {
        None => "?".to_string(),
        Some(d) if d < 1.0 => format!("{}h", jstext::number_text((d * HOURS_PER_DAY).floor())),
        Some(d) => format!("{}d", jstext::number_text(d.floor())),
    }
}

/// The capture time a `YYYY-MM-DD-HHMM` file name carries, NaN when it carries none.
fn capture_stamp(file: &str) -> f64 {
    let Some(m) = STAMP.captures(file) else {
        return f64::NAN;
    };
    let clock = |i: usize| m[i].parse::<f64>().unwrap_or(0.0);
    utc_day(&m[1]).map_or(f64::NAN, |day| day as f64 * MS_PER_DAY as f64 + (clock(2) * 60.0 + clock(3)) * MS_PER_MIN)
}

const UNREADABLE: &str = "(unreadable note: open it, then promote or skip it)";

/// The title of the ruling a note's text stands for, if any. A note that cannot be read counts, for it may quote him: the
/// error is its title, and it is tried again the next time.
fn judge(text: std::io::Result<String>, user: &str) -> Result<Option<String>, &'static str> {
    let text = text.map_err(|_| UNREADABLE)?;
    let first = || text.split('\n').map(jstext::trim).find(|l| !l.is_empty()).unwrap_or("");
    Ok(is_ruling(&text, user).then(|| PATTERNS.type_tag.replace(first(), "").into_owned()))
}

fn ruling_of(file: &str, title: String, written_ms: f64, now_ms: i64) -> Ruling {
    let days = age_days(file, Some(written_ms), now_ms);
    Ruling {
        id: file.strip_suffix(".md").unwrap_or(file).to_string(),
        file: file.to_string(),
        days,
        age: age_label(days),
        title,
        captured_ms: capture_stamp(file),
        written_ms,
    }
}

/// What a note was found to be at one time and size of its file: the ruling's title, or no ruling.
#[derive(Clone)]
struct Judged {
    stat: (f64, u64),
    title: Option<String>,
}

/// The judged notes of each inbox by file name, with the name of the user they were judged for.
static JUDGED: LazyLock<Mutex<HashMap<String, (String, HashMap<String, Judged>)>>> = LazyLock::new(Mutex::default);
const MOST_INBOXES: usize = 64;

fn judged_before(dir: &str, user: &str) -> HashMap<String, Judged> {
    let kept = JUDGED.lock().unwrap_or_else(PoisonError::into_inner);
    kept.get(dir).filter(|(whose, _)| whose == user).map(|(_, notes)| notes.clone()).unwrap_or_default()
}

fn keep_judged(dir: &str, user: &str, notes: HashMap<String, Judged>) {
    let mut kept = JUDGED.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.len() >= MOST_INBOXES {
        kept.clear();
    }
    kept.insert(dir.to_string(), (user.to_string(), notes));
}

/// The time and size of each file of a folder, from its one listing: no file is opened.
fn listed(dir: &str) -> HashMap<String, (f64, u64)> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((entry.file_name().to_string_lossy().into_owned(), (mtime_ms(&meta), meta.len())))
        })
        .collect()
}

/// The notes whose text the database holds only in part: it keeps a frontmatter block apart from the body.
fn fronted(env: &Env, scope: &str) -> Result<HashSet<String>, Unavailable> {
    let found = fronts(env, scope, &Wanted { stores: &["inbox"], keys: &[], in_force: false })?;
    Ok(found.into_iter().filter(|note| note.fields.as_ref().is_none_or(|fields| !fields.is_empty())).map(|note| note.file).collect())
}

/// The top-level inbox notes quoting the maintainer, oldest first. A note's text is the database's; its file is opened
/// only when it has a frontmatter block or has changed since the database read it. A note judged before at the same time
/// and size is not read again.
pub fn unpromoted_rulings(env: &Env, root: &str, now_ms: i64, user: &str) -> Result<Vec<Ruling>, Unavailable> {
    let root = &keyed_root(root, env);
    let dir = inbox_dir(root);
    let on_disk = listed(&dir);
    // A note moved away since the database read it is no note.
    let waiting: Vec<String> = pending_notes(env, root)?.into_iter().filter(|file| on_disk.contains_key(file)).collect();
    let mut judged = judged_before(&dir, user);
    judged.retain(|file, note| on_disk.get(file) == Some(&note.stat));
    let mut out = Vec::new();
    if !waiting.iter().all(|file| judged.contains_key(file)) {
        let scope = read_id_config(std::path::Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key;
        let apart = fronted(env, &scope)?;
        for note in documents(env, &scope, &["inbox"], &[])? {
            let Some(file) = note.file.strip_prefix("inbox/").filter(|name| waiting.iter().any(|one| one == name) && !judged.contains_key(*name)) else { continue };
            let Some(&stat) = on_disk.get(file) else { continue };
            let text = if !apart.contains(&note.file) && unchanged(env, &scope, &note.file, Some(stat))? {
                Ok(note.body.clone())
            } else {
                fs::read(jspath::join(Style::native(), &[&dir, file])).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            };
            match judge(text, user) {
                Ok(title) => drop(judged.insert(file.to_string(), Judged { stat, title })),
                Err(unread) => out.push(ruling_of(file, unread.to_string(), stat.0, now_ms)),
            }
        }
        keep_judged(&dir, user, judged.clone());
    }
    let titled = waiting.iter().filter_map(|file| judged.get(file).and_then(|note| Some((file, note.title.clone()?, note.stat.0))));
    out.extend(titled.map(|(file, title, written_ms)| ruling_of(file, title, written_ms, now_ms)));
    out.sort_by(|a, b| locale_compare(&a.file, &b.file));
    Ok(out)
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
    fn an_unreadable_note_waits_like_a_ruling() {
        assert_eq!(judge(Err(std::io::ErrorKind::PermissionDenied.into()), "Chris"), Err(UNREADABLE));
        assert_eq!(judge(Ok("plain note".to_string()), "Chris"), Ok(None));
    }

    #[test]
    fn a_note_is_judged_again_only_when_its_file_or_the_user_changed() {
        let dir = std::env::temp_dir().join(format!("kit-rulings-judged-{}", std::process::id()));
        let inbox = dir.join(".ai").join("inbox");
        std::fs::create_dir_all(&inbox).expect("fixture folder");
        std::fs::write(inbox.join("2026-01-01-0000-a.md"), "Ann said no worktrees").expect("fixture file");
        std::fs::write(inbox.join("2026-01-02-0000-b.md"), "a ruling: one checkout").expect("fixture file");
        let root = dir.to_string_lossy().into_owned();
        let env = crate::cache::testing::hydrated(&root);
        let titles = |user: &str| unpromoted_rulings(&env, &root, 0, user).expect("the database answers").into_iter().map(|r| r.title).collect::<Vec<_>>();
        assert_eq!(titles("Bob"), ["a ruling: one checkout"]);
        assert_eq!(titles("Ann"), ["Ann said no worktrees", "a ruling: one checkout"]);
        // The kept judgement answers, not a second reading.
        let held = inbox_dir(&root);
        let mut kept = judged_before(&held, "Ann");
        kept.get_mut("2026-01-02-0000-b.md").expect("judged").title = Some("kept".into());
        keep_judged(&held, "Ann", kept);
        assert_eq!(titles("Ann"), ["Ann said no worktrees", "kept"]);
        std::fs::write(inbox.join("2026-01-02-0000-b.md"), "a ruling: two checkouts, no more").expect("fixture file");
        assert_eq!(titles("Ann"), ["Ann said no worktrees", "a ruling: two checkouts, no more"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unpromoted_rulings_are_read_oldest_first() {
        let dir = std::env::temp_dir().join(format!("kit-rulings-{}", std::process::id()));
        let inbox = dir.join(".ai").join("inbox");
        std::fs::create_dir_all(&inbox).expect("fixture folder");
        let write = |name: &str, body: &str| std::fs::write(inbox.join(name), body).expect("fixture file");
        write("2026-01-02-0000-b.md", "(idea) a ruling: no worktrees\nmore");
        write("2026-01-01-0000-a.md", "\nanother directive");
        write("2026-01-03-0000-c.md", "plain");
        write("README.md", "a ruling");
        let now = utc_day("2026-01-03").expect("date") * MS_PER_DAY;
        let env = crate::cache::testing::hydrated(&dir.to_string_lossy());
        let found = unpromoted_rulings(&env, &dir.to_string_lossy(), now, "Chris").expect("the database answers");
        let shown: Vec<(&str, &str, &str)> = found.iter().map(|r| (r.id.as_str(), r.age.as_str(), r.title.as_str())).collect();
        assert_eq!(shown, [("2026-01-01-0000-a", "2d", "another directive"), ("2026-01-02-0000-b", "1d", "a ruling: no worktrees")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_unchanged_since_the_database_read_it_is_not_opened() {
        let dir = std::env::temp_dir().join(format!("kit-rulings-held-{}", std::process::id()));
        let inbox = dir.join(".ai").join("inbox");
        std::fs::create_dir_all(&inbox).expect("fixture folder");
        let note = inbox.join("2026-01-01-0000-a.md");
        std::fs::write(&note, "a ruling: no worktrees").expect("fixture file");
        let root = dir.to_string_lossy().into_owned();
        let env = crate::cache::testing::hydrated(&root);
        let titles = || unpromoted_rulings(&env, &root, 0, "Chris").expect("the database answers").into_iter().map(|r| r.title).collect::<Vec<_>>();
        // Other text of the same length and time: only a reader of the file would see it.
        let written = std::fs::metadata(&note).and_then(|m| m.modified()).expect("its time");
        let rewrite = |text: &str, at| {
            std::fs::write(&note, text).expect("fixture file");
            std::fs::File::options().write(true).open(&note).and_then(|f| f.set_modified(at)).expect("its time");
        };
        rewrite("a ruling: no worktreez", written);
        assert_eq!(titles(), ["a ruling: no worktrees"]);
        rewrite("a ruling: no worktreez", written + std::time::Duration::from_secs(5));
        assert_eq!(titles(), ["a ruling: no worktreez"]);
        std::fs::remove_file(&note).expect("fixture file");
        assert_eq!(titles(), [""; 0]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lines_are_limited_and_counted() {
        let ruling = |id: &str| Ruling { id: id.into(), file: String::new(), days: None, age: "2d".into(), title: "abcdef".into(), captured_ms: 0.0, written_ms: 0.0 };
        assert_eq!(ruling_lines(&[ruling("a"), ruling("b")], 1, 3), ["  a  2d  abc", "  +1 more: q inbox"]);
    }
}
