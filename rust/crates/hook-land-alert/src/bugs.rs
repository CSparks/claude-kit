//! The open bugs a landing touches (hooks/lib/open-bugs-reaching.mjs). The database names the open, urgent bug tickets that
//! speak of a changed file; only those are read. What a ticket's words say settles most of them, and git is asked at most
//! three times for all the rest together.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use hook_core::Call;
use hook_reply_rules::landed_commits::{Commit, CODE};
use hook_reply_rules::stop::or_empty;
use kit_base::exec::git;
use kit_base::git_index::tracked_paths;
use kit_base::repo_fs::index_file;
use kit_store::cache::{tickets_of_type, Front, Unavailable};
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

use crate::evidence::{cites, hubs, own_paths, Patches};
use crate::handoff::without_handoff_lists;

const SETTLED: [&str; 5] = ["review", "done", "superseded", "wontfix", "rejected"];
const URGENT: [&str; 2] = ["high", "critical"];
const GENERIC_NAME: &str = "CMakeLists.txt";
const ENTRY_STEMS: [&str; 3] = ["main", "entry", "lib"];

#[derive(Debug, Default)]
pub struct OpenBug {
    pub id: String,
    pub title: String,
    pub priority: String,
    pub matched: Vec<String>,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Finds the name of a changed file, or `Stem::` of one, without which no ticket reaches it. `None` for a list too long.
fn speaks_of(changed: &[String]) -> Option<Regex> {
    let names: BTreeSet<&str> = changed.iter().map(|path| base_name(path)).collect();
    let either = |name: &&str| [regex::escape(name), format!("{}::", regex::escape(stem(name)))];
    Regex::new(&names.iter().flat_map(either).collect::<Vec<_>>().join("|")).ok()
}

/// The files of the open, urgent bug tickets whose text may name one of the changed files.
fn candidates(call: &Call, root: &str, changed: &[String]) -> Result<Vec<String>, Unavailable> {
    let ai = Path::new(root).join(".ai");
    let tickets = or_empty(&call.env, root, tickets_of_type(&call.env, &read_id_config(&ai).key, "bug", &SETTLED))?;
    let speaks = speaks_of(changed);
    let may_reach = |front: &Front, body: &str| {
        let (Some(speaks), Some(fields)) = (&speaks, &front.fields) else { return true };
        // A list below its key is not among the fields.
        let unlisted = front.given("files") == Some("");
        unlisted || [body, &front.title, &front.summary].into_iter().chain(fields.values().map(String::as_str)).any(|text| speaks.is_match(text))
    };
    let direct = |file: &str| {
        let name = file.split_once('/').map(|(_, name)| name).filter(|name| !name.contains('/'));
        name.is_some_and(|name| name.ends_with(".md") && !name.starts_with('_') && name != "INDEX.md")
    };
    // A priority the database has not read yet counts as urgent; the ticket's own text decides then.
    let urgent = |front: &Front| front.fields.is_none() || is_urgent(front.field("priority"), &front.title);
    let found = tickets.iter().filter(|(front, body)| direct(&front.file) && urgent(front) && may_reach(front, body));
    Ok(found.map(|(front, _)| ai.join(&front.file).to_string_lossy().into_owned()).collect())
}

fn is_urgent(priority: &str, title: &str) -> bool {
    URGENT.contains(&priority.to_lowercase().as_str()) || title.to_lowercase().contains("crash")
}

/// The value of a `key: value` line.
fn line(text: &str, key: &str) -> String {
    let value = text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(':'));
    value.unwrap_or("").trim().to_string()
}

/// The paths the ticket's `files:` frontmatter lists, inline (`[a, b]`) or as `- a` lines below the key.
fn listed_files(text: &str) -> Vec<String> {
    static FRONT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^---\r?\n([\s\S]*?)\r?\n---"));
    static LIST: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^files:[ \t]*([^\r\n]*)\r?\n((?:[ \t]*-[ \t]+[^\n]*\n?)*)"));
    let front = format!("{}\n", FRONT.captures(text).map(|m| m.get(1).map_or("", |g| g.as_str())).unwrap_or(""));
    let Some(found) = LIST.captures(&front) else { return Vec::new() };
    let inline = found[1].trim_start_matches('[').trim_end_matches(']').to_string();
    let below = found[2].split('\n').map(|l| l.trim_start_matches([' ', '\t']).strip_prefix('-').map_or(l, |rest| rest.trim_start()));
    inline
        .split(',')
        .chain(below)
        .map(|f| f.trim().trim_matches(['"', '\'']).to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

/// A named path reaches a changed file when it is that file's full path, or a suffix of it holding a folder that no
/// other file of the repo shares; a bare file name never matches.
fn reaches(named: &str, path: &str, known: &BTreeSet<String>) -> bool {
    let tail = format!("/{named}");
    path == named || (named.contains('/') && path.ends_with(&tail) && known.iter().filter(|k| *k == named || k.ends_with(&tail)).count() == 1)
}

/// Every file git tracks, from its index; git is asked only for an index that cannot be read here.
fn tracked(call: &Call, root: &str) -> BTreeSet<String> {
    let index = index_file(root).and_then(|index| fs::read(index).ok());
    match index.as_deref().and_then(tracked_paths) {
        Some(paths) => paths.into_iter().map(|path| String::from_utf8_lossy(path).into_owned()).collect(),
        None => git(&["ls-files"], root, &call.env).lines().map(str::to_string).collect(),
    }
}

/// How the words of a ticket reach one changed file.
struct Mention {
    path: String,
    /// The `files:` list names it.
    listed: bool,
    /// The text names it.
    named: bool,
    /// The members the text names of it, as in `Stem::member`.
    members: BTreeSet<String>,
}

struct Ticket {
    bug: OpenBug,
    mentions: Vec<Mention>,
}

fn mentions(text: &str, changed: &[String], known: &BTreeSet<String>) -> Vec<Mention> {
    static PATHS: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?:[0-9A-Za-z_.-]+/)*[0-9A-Za-z_.-]+\.(?:{})(?-u:\b)", CODE.join("|"))));
    static MEMBERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)([A-Z][A-Za-z0-9_]{3,})::([0-9A-Za-z_]+)"));
    let bare = |mut name: &'_ str| -> String {
        while let Some(rest) = name.strip_prefix("./") {
            name = rest;
        }
        name.to_string()
    };
    let named: BTreeSet<String> = PATHS.find_iter(text).map(|found| bare(found.as_str())).filter(|name| base_name(name) != GENERIC_NAME).collect();
    let listed = listed_files(text);
    let mut members: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for found in MEMBERS.captures_iter(text) {
        if let (Some(name), Some(member)) = (found.get(1), found.get(2)) {
            members.entry(name.as_str()).or_default().insert(member.as_str().to_string());
        }
    }
    let mention = |path: &String| {
        let own_stem = stem(base_name(path));
        // An entry file is shared wiring: a mention in passing never reaches it, only the `files:` list does.
        let entry = ENTRY_STEMS.iter().any(|s| own_stem.eq_ignore_ascii_case(s));
        Mention {
            path: path.clone(),
            listed: listed.iter().any(|f| reaches(f, path, known)),
            named: !entry && named.iter().any(|f| reaches(f, path, known)),
            members: members.get(own_stem).cloned().unwrap_or_default(),
        }
    };
    changed.iter().map(mention).filter(|m| m.listed || m.named || !m.members.is_empty()).collect()
}

/// The open bugs the landed commits reach, and why they could not be looked up.
pub fn open_bugs(call: &Call, root: &str, landed: &[Commit]) -> Result<Vec<OpenBug>, Unavailable> {
    let mut changed: Vec<String> = Vec::new();
    for path in landed.iter().flat_map(|commit| &commit.files) {
        if !changed.contains(path) {
            changed.push(path.clone());
        }
    }
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let files = candidates(call, root, &changed)?;
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let mut known = tracked(call, root);
    known.extend(changed.iter().cloned());
    let mut tickets = Vec::new();
    for file in files {
        if call.time_is_up() {
            break;
        }
        let Some(text) = call.file_text(&file) else { continue };
        let bug = OpenBug { id: line(&text, "id"), title: line(&text, "title"), priority: line(&text, "priority"), matched: Vec::new() };
        if (!bug.id.is_empty() && landed.iter().any(|commit| cites(&commit.message, &bug.id))) || !is_urgent(&bug.priority, &bug.title) {
            continue;
        }
        let mentions = mentions(&without_handoff_lists(&text), &changed, &known);
        if !mentions.is_empty() {
            tickets.push(Ticket { bug, mentions });
        }
    }
    Ok(weighed(call, root, landed, tickets))
}

/// The tickets whose mentions still count once git has said what each file's history and change is.
fn weighed(call: &Call, root: &str, landed: &[Commit], tickets: Vec<Ticket>) -> Vec<OpenBug> {
    let paths_where = |wanted: fn(&Mention) -> bool| -> Vec<&str> {
        let paths: BTreeSet<&str> = tickets.iter().flat_map(|t| &t.mentions).filter(|m| wanted(m)).map(|m| m.path.as_str()).collect();
        paths.into_iter().collect()
    };
    let hubs = hubs(call, root, &paths_where(|m| m.named && !m.listed));
    let by_text = |m: &Mention| m.named && !m.listed && !hubs.contains(&m.path);
    let ids: Vec<&str> = tickets.iter().filter(|t| t.mentions.iter().any(by_text)).map(|t| t.bug.id.as_str()).collect();
    let own = own_paths(call, root, &ids);
    let patches = Patches::of(call, root, landed, &paths_where(|_| true));
    let counts = |ticket: &Ticket, m: &Mention| {
        let has_own_work = own.get(ticket.bug.id.as_str()).filter(|own| !own.is_empty());
        let reached = m.listed
            || (by_text(m) && has_own_work.is_none_or(|own| own.contains(&m.path)))
            || (!m.members.is_empty() && patches.change_member(&m.path, &m.members));
        reached && !patches.only_bump_a_version(&m.path)
    };
    let found = tickets.iter().map(|ticket| {
        let matched = ticket.mentions.iter().filter(|m| counts(ticket, m)).map(|m| m.path.clone()).collect();
        OpenBug { id: ticket.bug.id.clone(), title: ticket.bug.title.clone(), priority: ticket.bug.priority.clone(), matched }
    });
    found.filter(|bug: &OpenBug| !bug.matched.is_empty()).collect()
}
