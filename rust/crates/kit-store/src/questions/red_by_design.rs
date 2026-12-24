//! The named-debt tests of a project (hooks/lib/red-by-design.mjs): one file per entry in `<root>/.ai/red-by-design/`.
//! Writing and removing entries stays with the JavaScript `t red-by-design`.

use std::fs;
use std::io;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::time::MS_PER_DAY;

use crate::js::date_parse;
use crate::tickets::frontmatter::{field, frontmatter_block, list_field};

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

/// Whole days since the entry was written or renewed; None for an unreadable date.
pub fn age_days(entry: &RedEntry, now_ms: i64) -> Option<i64> {
    let at = date_parse(&format!("{}T00:00:00Z", entry.date), 0)?;
    Some((now_ms - at).div_euclid(MS_PER_DAY))
}
