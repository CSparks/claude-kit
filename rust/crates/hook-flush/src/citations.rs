//! The files `SESSION.md` cites that are not on disk (hooks/session-citations.mjs): a deliverable written to a temp
//! or relative path dies with its session and leaves such a citation.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use fancy_regex::Regex;
use hook_core::Call;
use kit_base::exec::git;
use kit_base::file_memo::FileMemo;
use kit_base::git_index::tracked_paths;
use kit_base::jspath::{self, Style};
use kit_base::jstext::SPACE_CLASS;
use kit_base::local_files;
use kit_base::repo_fs::index_file;

const LIST_MAX: usize = 8;
const LIVE_DATED_ENTRIES: u32 = 10;
const MAX_WORDS_AFTER_HOST_DIR: usize = 3;
const MANIFESTS: [&str; 2] = ["Cargo.toml", "package.json"];

struct Patterns {
    citation: Regex,
    spaced_drive: Regex,
    extension_end: Regex,
    url: Regex,
    not_a_path: Regex,
    clause_break: Regex,
    host_dir: Regex,
    stale: Regex,
    bare_file: Regex,
    dated: Regex,
}

/// None only if a pattern here does not compile, which the tests rule out.
static PATTERNS: LazyLock<Option<Patterns>> = LazyLock::new(|| {
    // JavaScript's `\s`, to go inside another class.
    let space = SPACE_CLASS.trim_start_matches('[').trim_end_matches(']');
    let token = format!(r#"[^{space}`'"()\[\]<>,;]"#);
    let ext = r"\.[A-Za-z0-9]{1,6}(?![A-Za-z0-9])";
    Some(Patterns {
        citation: Regex::new(&format!(r"(?:[A-Za-z]:/|[~.0-9A-Za-z_@-]*/){token}*{ext}")).ok()?,
        spaced_drive: Regex::new(&format!(r"[A-Za-z]:[\\/]{token}* {token}*[\\/]{token}*{ext}")).ok()?,
        extension_end: Regex::new(r"\.[A-Za-z0-9]{1,6}$").ok()?,
        url: Regex::new(&format!(r"[0-9A-Za-z_]+://[^{space}]+")).ok()?,
        not_a_path: Regex::new(r"^[0-9A-Za-z_]+://|[*?]").ok()?,
        clause_break: Regex::new(&format!(r"\n|;|\.(?=[{space}])")).ok()?,
        host_dir: Regex::new(&format!(r#"(?:^|[{space}(=`'"])((?:~/|/){token}*)"#)).ok()?,
        stale: Regex::new(r"(?i)(?<![0-9A-Za-z_])(?:stale|no longer exists?|renam[0-9A-Za-z_]*|not re-anchored|historical)(?![0-9A-Za-z_])").ok()?,
        bare_file: Regex::new(r"[0-9A-Za-z_-]+\.[A-Za-z0-9]{1,6}(?![0-9A-Za-z_])").ok()?,
        dated: Regex::new(r"^- \[[0-9]{4}-[0-9]{2}-[0-9]{2}").ok()?,
    })
});

fn matches<'t>(pattern: &Regex, text: &'t str) -> Vec<(usize, &'t str)> {
    pattern.find_iter(text).filter_map(Result::ok).map(|m| (m.start(), m.as_str())).collect()
}

fn keep(out: &mut Vec<String>, path: &str) {
    if !out.iter().any(|held| held == path) {
        out.push(path.to_string());
    }
}

/// The ends of the folders of another machine a clause names: a path just after one is relative to it.
fn host_dir_ends(patterns: &Patterns, clause: &str) -> Vec<usize> {
    let found = patterns.host_dir.captures_iter(clause).filter_map(Result::ok);
    found
        .filter_map(|captures| {
            let token = captures.get(1)?.as_str().trim_end_matches(['.', ':', ')']);
            let bare = token.strip_suffix('/').unwrap_or(token);
            let last = bare.rsplit('/').next().unwrap_or("");
            (bare.len() > 1 && (token.ends_with('/') || !last.contains('.'))).then(|| captures.get(0).map(|m| m.end()))?
        })
        .collect()
}

fn follows_host_dir(clause: &str, at: usize, ends: &[usize]) -> bool {
    ends.iter().rev().find(|end| **end <= at).is_some_and(|end| clause[*end..at].split_whitespace().count() <= MAX_WORDS_AFTER_HOST_DIR)
}

/// The path-shaped tokens of a text.
fn cited_paths(patterns: &Patterns, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut scrubbed = patterns.url.replace_all(text, " ").into_owned();
    for (_, path) in matches(&patterns.spaced_drive, &scrubbed.clone()) {
        // The first word of a folder name holding a space carries no extension; one that does ends a path.
        let first = path.split(' ').next().unwrap_or(path);
        if !patterns.extension_end.is_match(first).unwrap_or(true) {
            keep(&mut out, path);
            scrubbed = scrubbed.replacen(path, &" ".repeat(path.len()), 1);
        }
    }
    for clause in patterns.clause_break.split(&scrubbed).filter_map(Result::ok) {
        let hosts = host_dir_ends(patterns, clause);
        for (at, found) in matches(&patterns.citation, clause) {
            let raw = found.trim_end_matches(['.', ',', ';', ':', ')']);
            let drive = raw.as_bytes().get(1) == Some(&b':') && raw.starts_with(|c: char| c.is_ascii_alphabetic());
            // A token with a letter before its extension is a path; `23.6/22.8/22.1` is a run of timings.
            let lettered = raw.rsplit_once('.').is_some_and(|(stem, _)| stem.chars().any(|c| c.is_ascii_alphabetic()));
            let other = raw.is_empty() || patterns.not_a_path.is_match(raw).unwrap_or(true) || raw.starts_with(['/', '~']) || !raw.contains('/');
            if !other && (drive || lettered) && !follows_host_dir(clause, at, &hosts) {
                keep(&mut out, raw);
            }
        }
    }
    out
}

/// What some line calls stale or renamed: history, cleared wherever it is cited.
fn declared_stale(patterns: &Patterns, lines: &[&str]) -> Vec<String> {
    let marked: Vec<&str> = lines.iter().copied().filter(|line| patterns.stale.is_match(line).unwrap_or(false)).collect();
    let marked = marked.join("\n");
    let mut declared = cited_paths(patterns, &marked);
    declared.extend(matches(&patterns.bare_file, &marked).into_iter().map(|(_, name)| name.to_string()));
    declared
}

/// The text without the dated entries past the newest few.
fn live_text(patterns: &Patterns, lines: &[&str]) -> String {
    let (mut dated, mut history) = (0, false);
    let kept = lines.iter().copied().filter(|line| {
        if patterns.dated.is_match(line).unwrap_or(false) {
            dated += 1;
            history = dated > LIVE_DATED_ENTRIES;
        } else if !line.starts_with(char::is_whitespace) && !line.trim().is_empty() {
            history = false;
        }
        !history
    });
    kept.collect::<Vec<_>>().join("\n")
}

fn outside_root(root: &str, path: &str) -> bool {
    let style = Style::native();
    if !jspath::is_absolute(style, path) {
        return false;
    }
    let relative = jspath::relative(style, &jspath::resolve(style, "", &[root]), &jspath::resolve(style, "", &[path]));
    relative == ".." || relative.starts_with(&format!("..{}", std::path::MAIN_SEPARATOR)) || jspath::is_absolute(style, &relative)
}

/// The folders of the repo's tracked manifests, read from its index once per state of it. Git is asked only for an index
/// that cannot be read here.
fn packages(call: &Call, root: &str) -> Arc<Vec<String>> {
    static KEPT: FileMemo<Vec<String>> = FileMemo::new();
    let style = Style::native();
    let folder = |file: &str| jspath::dirname(style, &jspath::resolve(style, root, &[file]));
    let Some(index) = index_file(root) else { return Arc::default() };
    KEPT.get(&index, || match std::fs::read(&index).ok().as_deref().and_then(tracked_paths) {
        Some(paths) => {
            let names = paths.into_iter().map(String::from_utf8_lossy);
            names.filter(|path| MANIFESTS.contains(&path.rsplit('/').next().unwrap_or(""))).map(|path| folder(&path)).collect()
        }
        None => {
            let globs = MANIFESTS.map(|name| format!(":(glob)**/{name}"));
            git(&["ls-files", "--", &globs[0], &globs[1]], root, &call.env).lines().map(folder).collect()
        }
    })
}

/// The paths in the repo a text cites and calls neither stale nor renamed.
fn live_citations(root: &str, text: &str) -> Vec<String> {
    let Some(patterns) = PATTERNS.as_ref() else { return Vec::new() };
    let lines: Vec<&str> = text.split('\n').collect();
    let declared = declared_stale(patterns, &lines);
    let mut cited = cited_paths(patterns, &live_text(patterns, &lines));
    cited.retain(|path| !declared.iter().any(|d| path == d || path.ends_with(&format!("/{d}"))) && !outside_root(root, path));
    cited
}

fn missing(call: &Call, root: &str, cited: &[String]) -> Vec<String> {
    let style = Style::native();
    let there = |base: &str, path: &str| local_files::exists(&jspath::resolve(style, base, &[path]));
    let mut absent: Vec<String> = cited.iter().filter(|path| !there(root, path)).cloned().collect();
    if absent.is_empty() {
        return absent;
    }
    // A relative citation may be written from a tracked package folder or its `src`.
    let packages = packages(call, root);
    let sources: Vec<String> = packages.iter().map(|dir| jspath::join(style, &[dir, "src"])).collect();
    absent.retain(|path| jspath::is_absolute(style, path) || !std::iter::once(root).chain(packages.iter().chain(&sources).map(String::as_str)).any(|base| there(base, path)));
    absent
}

/// The warning about the dead citations of the anchor `file`, empty when there are none. The text is read once per version
/// of the anchor; the disk is asked each time, for a cited file can go while the anchor stays.
pub fn warning(call: &Call, root: &Path, file: &str, anchor: &str) -> String {
    static KEPT: FileMemo<Vec<String>> = FileMemo::new();
    let root = root.to_string_lossy();
    let absent = missing(call, &root, &KEPT.get(file, || live_citations(&root, anchor)));
    if absent.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = absent.iter().take(LIST_MAX).map(|path| format!("    {path}")).collect();
    let more = if absent.len() > LIST_MAX { format!("\n    (+{} more)", absent.len() - LIST_MAX) } else { String::new() };
    format!(
        "⚠ SESSION.md cites {} artifact path(s) that do NOT exist on disk:\n{}{more}\nRe-anchor each: t session --fix \"<old>\" \"<new>\" --all. History that cites a path that is gone stays as written: one line saying the path is stale or renamed clears it (t session \"<path> is stale: <why>\"). A cited artifact that died with its session is a lost deliverable.\n",
        absent.len(),
        shown.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::{cited_paths, PATTERNS};

    #[test]
    fn a_path_is_cited_with_or_without_a_space_in_its_folder() {
        let patterns = PATTERNS.as_ref().expect("the patterns compile");
        let cited = cited_paths(patterns, "see docs/a.md and C:/Users/Chris Sparks/x/y.md, 23.6/22.8/22.1 ms, http://a/b.md");
        assert_eq!(cited, ["C:/Users/Chris Sparks/x/y.md", "docs/a.md"]);
    }
}
