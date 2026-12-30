//! `q show <id> [<id> …] [--project <name>]`: work items in full (scripts/q-show.mjs). Above the text of an item stand its
//! file, the decisions that replaced it, the commits that landed it and who was asked about it.

use std::sync::LazyLock;

use kit_base::local_path::LocalPath;
use kit_base::{jspath, jstext, local_files};
use kit_store::questions::question_asks::asked_entries;
use regex::Regex;

use crate::ctx::{dirname, Ctx};
use crate::decision_links::links;
use crate::{item_file, project, Stop};

const USAGE: &str = "usage: q show <id> [<id> ...] [--project <name>]   (e.g. q show KIT-T287 KIT-T288)";
const DECISIONS: &str = "/decisions";

static LANDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^- \[([0-9]{4}-[0-9]{2}-[0-9]{2}) [0-9]{2}:[0-9]{2}\] \(landed\) ([0-9a-f]{7,40})(?-u:\b)").expect("a pattern of this crate compiles")
});
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mR)^id:[ \t]*(\S+)").expect("a pattern of this crate compiles"));
static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mR)^title:[ \t]*([^\r\n\u{2028}\u{2029}]+)").expect("a pattern of this crate compiles"));

/// The items asked for, one after the other.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub lines: Vec<String>,
    /// What the command says beside the answer when it fails: some of several ids are in no store.
    pub fault: Option<String>,
}

struct Asked {
    ids: Vec<String>,
    project: Option<String>,
}

fn parse(args: &[String]) -> Result<Asked, Stop> {
    let mut asked = Asked { ids: Vec::new(), project: None };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let inline = ["--project", "--scope"].into_iter().find_map(|flag| Some((flag, arg.strip_prefix(flag)?.strip_prefix('=')?)));
        let (flag, value) = match (inline, arg.as_str()) {
            (Some((flag, value)), _) => (flag, Some(value.to_string())),
            (None, "--project" | "--scope") => (arg.as_str(), args.next().cloned()),
            _ => {
                asked.ids.push(arg.clone());
                continue;
            }
        };
        asked.project = Some(value.filter(|value| !value.is_empty()).ok_or_else(|| Stop::message(format!("{flag} takes a value")))?);
    }
    Ok(asked)
}

fn read(file: &str) -> Result<String, Stop> {
    let bytes = local_files::read(file).map_err(|error| Stop::message(format!("{file}: {error}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn landed(text: &str) -> Option<String> {
    let all: Vec<_> = LANDED.captures_iter(text).collect();
    all.last().map(|last| format!("LANDED COMMITS: {} (last {} {})", all.len(), &last[2], &last[1]))
}

/// The lines above a decision that a later one replaced, whole or in part.
fn replaced(file: &str, text: &str) -> Vec<String> {
    let store = dirname(file);
    if !jspath::slashed(&store).ends_with(DECISIONS) {
        return Vec::new();
    }
    let Some(id) = ID.captures(text) else { return Vec::new() };
    let ai_dir = dirname(&store);
    let named = |other: &str| {
        let text = item_file::find_in(&ai_dir, other).and_then(|file| read(&file).ok()).unwrap_or_default();
        let title = TITLE.captures(&text).map(|title| format!(" ({})", jstext::trim(&title[1])));
        format!("{other}{}", title.unwrap_or_default())
    };
    let links = links(&ai_dir, &id[1]);
    let whole = links.superseded_by.iter().map(|other| {
        format!("SUPERSEDED BY {}: this decision no longer stands as written; the rule is {other} (q show {other})", named(other))
    });
    let part = links.amended_by.iter().map(|(other, clause)| {
        let (part, that) = if clause.is_empty() { ("one part".to_string(), "that part".to_string()) } else { (format!("clause {clause}"), format!("clause {clause}")) };
        format!("AMENDED ({part}) BY {}: {that} is replaced by {other} (q show {other}); the rest of this decision stands", named(other))
    });
    whole.chain(part).collect()
}

fn item(file: &str) -> Result<Vec<String>, Stop> {
    let text = read(file)?.replace("\r\n", "\n");
    let text = text.trim_end_matches(jstext::is_space);
    let asked = asked_entries(text).pop().map(|ask| format!("ASKED: {} {}", ask.session, ask.date));
    let above = std::iter::once(format!("# {file}")).chain(replaced(file, text)).chain(landed(text)).chain(asked);
    Ok(above.chain(text.split('\n').map(str::to_string)).collect())
}

pub fn shown(ctx: &Ctx, args: &[String], root: &LocalPath) -> Result<Shown, Stop> {
    let asked = parse(args)?;
    let ids: Vec<&str> = asked.ids.iter().map(|id| jstext::trim(id)).filter(|id| !id.is_empty()).collect();
    if ids.is_empty() {
        return Ok(Shown { lines: vec![USAGE.to_string()], fault: None });
    }
    let store = asked.project.as_deref().map(|name| project::store(ctx, name)).transpose()?;
    let found = |id: &str| match &store {
        Some((name, ai_dir)) => item_file::find_in(ai_dir, id).ok_or_else(|| format!("project {name}")),
        None => item_file::find(ctx, id, root).ok_or_else(|| "the project, framework or registered stores".to_string()),
    };
    let mut shown = Shown::default();
    let mut misses = 0;
    for id in &ids {
        let lines = match found(id) {
            Ok(file) => item(&file)?,
            Err(place) => {
                misses += 1;
                vec![format!("q show: no item '{id}' in {place}")]
            }
        };
        if ids.len() == 1 {
            shown.lines = lines;
        } else {
            shown.lines.extend(std::iter::once(format!("===== {id} =====")).chain(lines).chain([String::new()]));
        }
    }
    let of = asked.ids.len();
    shown.fault = (misses > 0 && of > 1).then(|| format!("q show: {misses} of {of} ids not found (listed above)."));
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn the_project_is_read_from_anywhere() {
        for line in ["A --project kit B", "--scope=kit A B", "A B --project=kit"] {
            let asked = parse(&args(line)).unwrap();
            assert_eq!((asked.ids.join(" "), asked.project.as_deref()), ("A B".to_string(), Some("kit")), "{line}");
        }
        assert_eq!(parse(&args("A --project")).err(), Some(Stop::message("--project takes a value")));
    }

    #[test]
    fn the_last_landed_commit_is_named_with_the_count() {
        let text = "- [2026-01-02 03:04] (landed) abcdef1 one\n- [2026-02-03 04:05] (landed) 1234567 two\n- [2026-02-03 04:05] (landed) 123456";
        assert_eq!(landed(text).as_deref(), Some("LANDED COMMITS: 2 (last 1234567 2026-02-03)"));
        assert_eq!(landed("none"), None);
    }
}
