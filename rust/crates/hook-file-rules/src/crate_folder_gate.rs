//! A Write that creates a file in a folder a Cargo workspace takes as a member must create that crate's `Cargo.toml`
//! first (hooks/lib/crate-folder-gate.mjs): a member folder with no manifest makes every cargo command in the workspace
//! fail. Fail-open: a workspace or glob this cannot read judges nothing.

use std::fs;
use std::path::Path;

use kit_base::jspath::{basename, dirname, join, resolve, Style};

use crate::pattern::{lazy, pattern, slashed};

pub const MANIFEST: &str = "Cargo.toml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// The member folder without a manifest.
    pub dir: String,
    pub rel: String,
    /// The workspace pattern that matches it.
    pub member: String,
    /// The workspace manifest.
    pub workspace: String,
}

/// Where a crate with no target stands after a write (KIT-T2295, DIFFERENCES.md). Both are reported: they differ in
/// what the writer is told to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateBatch {
    /// The write was the crate's own manifest, which the folder gate makes the first file: the target is the next write.
    InProgress,
    /// Another file of the crate was written and no target stands: the crate was left broken.
    LeftBroken,
}

/// For a crate `crate_dir` that has no target, what the write of `written` (absolute) says about it.
pub fn crate_batch(written: &str, crate_dir: &str) -> CrateBatch {
    let manifest = join(Style::native(), &[crate_dir, MANIFEST]);
    if slashed(written).eq_ignore_ascii_case(&slashed(&manifest)) { CrateBatch::InProgress } else { CrateBatch::LeftBroken }
}

/// True when the manifest text declares a workspace.
pub fn is_workspace(text: &str) -> bool {
    lazy!(r"(?m)^{S}*\[workspace\]").is_match(text)
}

/// The entries of the `key = [..]` list of the `[workspace]` table, slashed, without `./` or a trailing slash.
pub fn list_of(text: &str, key: &str) -> Vec<String> {
    let Some(table) = lazy!(r"(?m)^{S}*\[workspace\]").find(text) else { return Vec::new() };
    let list = pattern(&format!(r"(?m)^{{S}}*{key}{{S}}*={{S}}*\[([^\]]*)\]"));
    let Some(found) = list.captures(&text[table.start()..]) else { return Vec::new() };
    let bare = lazy!(r"#[^\n\r]*").replace_all(&found[1], "").into_owned();
    lazy!(r#""([^"']*)"|'([^"']*)'"#)
        .captures_iter(&bare)
        .filter_map(|c| c.get(1).or_else(|| c.get(2)))
        .map(|m| {
            let entry = slashed(m.as_str());
            entry.strip_prefix("./").unwrap_or(&entry).trim_end_matches('/').to_string()
        })
        .collect()
}

/// A cargo member pattern: `*` and `?` stay inside one path segment, `**` crosses segments, a character class is not
/// read.
fn matches_member(member: &str, rel: &str) -> bool {
    if member.contains(['[', ']', '{', '}']) {
        return false;
    }
    let escaped = |part: &str| -> String {
        part.chars()
            .map(|c| match c {
                '.' | '+' | '^' | '$' | '(' | ')' | '|' | '\\' => format!("\\{c}"),
                '*' => "[^/]*".to_string(),
                '?' => "[^/]".to_string(),
                other => other.to_string(),
            })
            .collect()
    };
    let source = member.split("**").map(escaped).collect::<Vec<_>>().join(".*");
    regex::Regex::new(&format!("^{source}$")).is_ok_and(|re| re.is_match(rel))
}

/// The first pattern that matches `rel`.
pub fn matching<'a>(patterns: &'a [String], rel: &str) -> Option<&'a str> {
    patterns.iter().map(String::as_str).find(|member| matches_member(member, rel))
}

/// `file` is the path a Write is about to create, `exists` whether it is already there.
pub fn crate_folder_violation(file: &str, exists: bool, cwd: &str) -> Option<Violation> {
    let style = Style::native();
    if exists {
        return None;
    }
    let target = resolve(style, cwd, &[file]);
    let mut bare: Vec<String> = Vec::new();
    let mut dir = dirname(style, &target);
    loop {
        let manifest = join(style, &[&dir, MANIFEST]);
        if Path::new(&manifest).exists() {
            let text = String::from_utf8_lossy(&fs::read(&manifest).ok()?).into_owned();
            if !is_workspace(&text) {
                return None;
            }
            let (members, excluded) = (list_of(&text, "members"), list_of(&text, "exclude"));
            return bare.iter().find_map(|candidate| {
                // Every candidate is a folder below `dir`.
                let rel = slashed(candidate.strip_prefix(dir.as_str())?).trim_start_matches('/').to_string();
                let member = matching(&members, &rel)?;
                let its_manifest = basename(style, &target) == MANIFEST && dirname(style, &target) == *candidate;
                if matching(&excluded, &rel).is_some() || its_manifest {
                    return None;
                }
                Some(Violation { dir: candidate.clone(), rel, member: member.to_string(), workspace: manifest.clone() })
            });
        }
        let parent = dirname(style, &dir);
        if parent == dir {
            return None;
        }
        bare.push(std::mem::replace(&mut dir, parent));
    }
}

#[cfg(test)]
mod tests;
