//! The named-debt tests of a project (hooks/lib/red-by-design.mjs): one file per entry in `<root>/.ai/red-by-design/`.
//! `t red-by-design` is the only writer of them.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::time::MS_PER_DAY;
use kit_base::{jstext, local_files, Env};
use regex::Regex;

use super::js::collapse_space;
use crate::command::file_error;
use crate::js::{self, date_parse, iso_string};
use crate::store_writes::{remove_as_verb, write_as_verb};
use crate::tickets::frontmatter::{field, frontmatter_block, list_field};
use crate::tickets::id_utils::id_exists;

pub const RED_DIR: &str = "red-by-design";
pub const STALE_DAYS: i64 = 14;
pub const UNSIGNED: &str = "unsigned";

#[derive(Clone, Debug, PartialEq)]
pub struct RedEntry {
    pub test: String,
    pub decided_by: Vec<String>,
    pub reason: String,
    pub owner: String,
    pub date: String,
    pub file: String,
}

fn parse_entry(text: &str, file: &str) -> Option<RedEntry> {
    let fm = frontmatter_block(text);
    let test = field(fm, "test");
    let decided_by = list_field(fm, "decided_by");
    if test.is_empty() || decided_by.is_empty() {
        return None;
    }
    let owner = Some(field(fm, "owner")).filter(|o| !o.is_empty()).unwrap_or_else(|| UNSIGNED.to_string());
    Some(RedEntry { test, decided_by, reason: field(fm, "reason"), owner, date: field(fm, "date"), file: file.to_string() })
}

fn entries(root: &str) -> io::Result<Vec<RedEntry>> {
    let dir = jspath::join(Style::native(), &[root, ".ai", RED_DIR]);
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir)? {
        names.extend(entry?.file_name().into_string().ok().filter(|n| n.ends_with(".md")));
    }
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let mut out = Vec::new();
    for name in names {
        let bytes = fs::read(jspath::join(Style::native(), &[&dir, &name]))?;
        out.extend(parse_entry(&String::from_utf8_lossy(&bytes), &name));
    }
    Ok(out)
}

/// Empty on any read error.
pub fn read_entries(root: &str) -> Vec<RedEntry> {
    entries(root).unwrap_or_default()
}

/// An entry as it is asked for.
pub struct Wish<'a> {
    pub test: &'a str,
    pub decided_by: &'a [String],
    pub reason: &'a str,
    /// Who fixes it, "" for [`UNSIGNED`].
    pub owner: &'a str,
}

pub struct Written {
    pub file: String,
    /// The test had an entry, which is replaced.
    pub is_renewed: bool,
    pub date: String,
}

const DATE_CHARS: usize = 10;
const BODY: &str = "Red by design: written by `t red-by-design`, never by hand. Renew with `t red-by-design add`, clear with `t red-by-design remove`.";

fn one_line(text: &str) -> String {
    jstext::trim(&collapse_space(text).replace('"', "'")).to_string()
}

/// The file of the entry of a test already on one line.
fn file_of(root: &str, test: &str) -> String {
    static NOT_NAMED: LazyLock<Regex> = LazyLock::new(|| js::regex("[^a-z0-9]+"));
    let lower = test.to_lowercase();
    let slug = NOT_NAMED.replace_all(&lower, "-");
    jspath::join(Style::native(), &[root, ".ai", RED_DIR, &format!("{}.md", slug.trim_matches('-'))])
}

/// Adds the entry of a test or renews it. The error is the refusal to print; nothing is written then.
pub fn write_entry(env: &Env, root: &str, wish: &Wish, now_ms: i64) -> Result<Written, String> {
    static ID: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^[A-Za-z][A-Za-z0-9]*-[DT]\d+$"));
    let (test, reason, owner) = (one_line(wish.test), one_line(wish.reason), one_line(wish.owner));
    if test.is_empty() {
        return Err("red-by-design: a test name or file is required".into());
    }
    if wish.decided_by.is_empty() {
        return Err("red-by-design: --decided-by <decision or ticket id,...> is required: every entry cites the id that rules it red".into());
    }
    if let Some(bad) = wish.decided_by.iter().find(|id| !ID.is_match(id)) {
        return Err(format!("red-by-design: '{bad}' is not a decision or ticket id (KEY-D### or KEY-T###)"));
    }
    let ai = jspath::join(Style::native(), &[root, ".ai"]);
    for id in wish.decided_by {
        if !id_exists(Path::new(&ai), id).map_err(|why| file_error(&why, "scandir", &ai))? {
            return Err(format!("red-by-design: {id} is not in this store (cite an id the store holds)"));
        }
    }
    if reason.is_empty() {
        return Err("red-by-design: --reason \"<one line>\" is required".into());
    }
    let (file, folder) = (file_of(root, &test), jspath::join(Style::native(), &[&ai, RED_DIR]));
    let is_renewed = local_files::exists(&file);
    let date = iso_string(now_ms)[..DATE_CHARS].to_string();
    let owner = if owner.is_empty() { UNSIGNED } else { &owner };
    let text = format!(
        "---\ntest: \"{test}\"\ndecided_by: [{}]\nreason: \"{reason}\"\nowner: \"{owner}\"\ndate: {date}\n---\n\n{BODY}\n",
        wish.decided_by.join(", ")
    );
    fs::create_dir_all(&folder).map_err(|why| file_error(&why, "mkdir", &folder))?;
    write_as_verb(env, &file, &text, now_ms).map_err(|why| file_error(&why, "open", &file))?;
    Ok(Written { file, is_renewed, date })
}

/// Takes the entry of a test away and returns its file. The error is the refusal to print.
pub fn remove_entry(env: &Env, root: &str, test: &str, now_ms: i64) -> Result<String, String> {
    let file = file_of(root, &one_line(test));
    if !local_files::exists(&file) {
        return Err(format!("red-by-design: no entry for '{test}' (t red-by-design list)"));
    }
    remove_as_verb(env, &file, now_ms).map_err(|why| file_error(&why, "unlink", &file))?;
    Ok(file)
}

/// Whole days since the entry was written or renewed; None for an unreadable date.
pub fn age_days(entry: &RedEntry, now_ms: i64) -> Option<i64> {
    let at = date_parse(&format!("{}T00:00:00Z", entry.date), 0)?;
    Some((now_ms - at).div_euclid(MS_PER_DAY))
}
