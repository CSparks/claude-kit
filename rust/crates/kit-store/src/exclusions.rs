//! The one exclusion system of the gates (hooks/lib/exclusions.mjs): `.claude-kit-ignore.yaml` path globs and in-source
//! comment markers. Any error means "not excluded".

use std::collections::BTreeSet;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use regex::{Regex, RegexBuilder};

use crate::block_triage::triage_text;
use crate::config::unquote;
use crate::js::{pattern, DOT};

const IGNORE_FILE: &str = ".claude-kit-ignore.yaml";

/// `(check id, globs)` in file order; empty for a missing file.
pub fn load_ignore_config(root: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let Ok(bytes) = std::fs::read(Path::new(root).join(IGNORE_FILE)) else {
        return out;
    };
    let key = pattern!(&format!(r"^([^\s#:][^:]*?):\s*(#{DOT}*)?$"));
    let item = pattern!(&format!(r"^\s+-\s*({DOT}+?)\s*(#{DOT}*)?$"));
    let comment = pattern!(&format!(r"\s+#{DOT}*$"));
    let mut current: Option<usize> = None;
    for raw in String::from_utf8_lossy(&bytes).split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw).replace('\t', "  ");
        let trimmed = jstext::trim(&line);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(found) = key.captures(&line) {
            let name = unquote(jstext::trim(&found[1])).to_string();
            current = Some(out.iter().position(|(k, _)| *k == name).unwrap_or_else(|| {
                out.push((name, Vec::new()));
                out.len() - 1
            }));
            continue;
        }
        if let (Some(found), Some(at)) = (item.captures(&line), current) {
            let glob = comment.replace(unquote(jstext::trim(&found[1])), "").into_owned();
            // A key that is the empty string is no key, as in the JavaScript.
            if !glob.is_empty() && !out[at].0.is_empty() {
                out[at].1.push(glob);
            }
        }
    }
    out
}

/// The one glob dialect: `**` any depth, `*` within a segment, `?` one character, matched whole.
pub fn glob_to_regexp(glob: &str) -> Option<Regex> {
    let g = glob.strip_prefix("./").or_else(|| glob.strip_prefix('/')).unwrap_or(glob);
    let mut re = String::from("^");
    let mut chars = g.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                re.push_str(DOT);
                re.push('*');
                if chars.peek() == Some(&'/') {
                    chars.next();
                }
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            _ => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).ok()
}

/// A root-relative, forward-slash path for glob matching.
pub fn rel_for_glob(root: &str, file_path: &str) -> String {
    let file = file_path.replace('\\', "/");
    let root = root.replace('\\', "/");
    let root = root.strip_suffix('/').unwrap_or(&root);
    let mut rel = file.as_str();
    if !root.is_empty() && file.to_lowercase().starts_with(&format!("{}/", root.to_lowercase())) {
        let skip = root.chars().count() + 1;
        rel = file.char_indices().nth(skip).map_or("", |(at, _)| &file[at..]);
    }
    rel.strip_prefix("./").or_else(|| rel.strip_prefix('/')).unwrap_or(rel).to_string()
}

/// Do the filesystem's names ignore letter case.
pub(crate) const FOLDS_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// The real path of the nearest existing ancestor of `full`, with the rest of `full` after it.
fn real_path(full: &str) -> Option<String> {
    let mut dir = full.to_string();
    loop {
        if let Some(real) = jspath::realpath(&dir) {
            return Some(format!("{}{}", jspath::slashed(&real).trim_end_matches('/'), &jspath::slashed(full)[dir.len()..]));
        }
        let parent = jspath::dirname(Style::native(), &dir);
        if parent == dir || !full.starts_with(&parent) {
            return None;
        }
        dir = parent;
    }
}

/// The other names a path has under `root`: with `.` and `..` collapsed, and by real path when that stays inside the
/// root. A root or path that is not absolute has only the first.
pub(crate) fn true_forms(root: &str, file_path: &str) -> Vec<String> {
    if !jspath::is_absolute(Style::native(), root) {
        return Vec::new();
    }
    let full = jspath::resolve(Style::native(), root, &[file_path]);
    let mut forms = vec![rel_for_glob(root, &full)];
    let real = real_path(&full).zip(jspath::realpath(root));
    if let Some((target, base)) = real {
        let rel = rel_for_glob(&base, &target);
        if rel != jspath::slashed(&target) {
            forms.push(rel);
        }
    }
    forms
}

/// Does the path match a glob under `check_id` or the catch-all `*` / `all`? An exclusion exempts, so every name the
/// path has must be covered: `docs/../src/a.rs` is not under `docs/`.
pub fn path_excluded(root: &str, check_id: &str, file_path: &str) -> bool {
    let config = load_ignore_config(root);
    let globs: Vec<Regex> = [check_id, "*", "all"]
        .iter()
        .flat_map(|id| config.iter().filter(move |(k, _)| k == id).flat_map(|(_, globs)| globs))
        .filter_map(|glob| glob_to_regexp(glob))
        .collect();
    let given = rel_for_glob(root, file_path);
    // A real path carries the letter case on disk, so where the filesystem ignores case the other names ignore it too.
    let folded: Vec<Regex> = globs
        .iter()
        .filter_map(|re| RegexBuilder::new(re.as_str()).case_insensitive(FOLDS_CASE).build().ok())
        .collect();
    globs.iter().any(|re| re.is_match(&given))
        && true_forms(root, file_path).iter().all(|rel| folded.iter().any(|re| re.is_match(rel)))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Excluded {
    pub whole_file: bool,
    /// 1-based line numbers.
    pub lines: BTreeSet<usize>,
}

/// The lines the in-source markers exclude from `check_id`, in the `//`, `#` and `--` comment styles.
pub fn marker_excluded_lines(source: &str, check_id: &str) -> Excluded {
    const COMMENT: &str = "(?://|#|--)";
    const ID: &str = r"([\w*-]+(?:\s*,\s*[\w*-]+)*)";
    let file = pattern!(&format!(r"{COMMENT}\s*claude-kit-ignore-file\s+{ID}"));
    let start = pattern!(&format!(r"{COMMENT}\s*claude-kit-ignore-start\s+{ID}"));
    let end = pattern!(&format!(r"{COMMENT}\s*claude-kit-ignore-end\b"));
    let next = pattern!(&format!(r"{COMMENT}\s*claude-kit-ignore-line\s+{ID}"));
    let trail = pattern!(&format!(r"{COMMENT}\s*claude-kit-ignore\s+{ID}\s*$"));
    let applies = |re: &Regex, line: &str| {
        re.captures(line).map(|found| found[1].split(',').map(jstext::trim).any(|id| id == check_id || id == "all" || id == "*"))
    };
    let mut out = Excluded::default();
    let mut open = false;
    for (index, line) in source.split('\n').enumerate() {
        let number = index + 1;
        if applies(file, line) == Some(true) {
            out.whole_file = true;
            continue;
        }
        if let Some(mine) = applies(start, line) {
            open |= mine;
            continue;
        }
        if end.is_match(line) {
            open = false;
            continue;
        }
        if applies(next, line) == Some(true) {
            out.lines.insert(number + 1);
            continue;
        }
        if applies(trail, line) == Some(true) || open {
            out.lines.insert(number);
        }
    }
    out
}

/// How to exclude, appended to a gate's block or warning, then the block-triage text.
pub fn exclude_footer(check_id: &str, transcript: &str) -> String {
    let lines = [
        String::new(),
        format!("To exclude from this check (id: {check_id}) — add ONE:"),
        "  • path glob in .claude-kit-ignore.yaml:".into(),
        format!("      {check_id}:"),
        "        - path/to/dir/**".into(),
        "  • in-source marker (// or # or --):".into(),
        format!("      // claude-kit-ignore-start {check_id}"),
        "      ...excluded lines...".into(),
        "      // claude-kit-ignore-end".into(),
        format!("    (or // claude-kit-ignore-file {check_id} | // claude-kit-ignore-line {check_id} | trailing // claude-kit-ignore {check_id})"),
        String::new(),
        triage_text(transcript).into(),
        String::new(),
    ];
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_and_markers() {
        let matches = |g: &str, p: &str| glob_to_regexp(g).unwrap().is_match(p);
        assert!(matches("src/**/*.rs", "src/a.rs") && matches("src/**/*.rs", "src/a/b.rs"));
        assert!(!matches("src/*.rs", "src/a/b.rs") && matches("./a?c", "abc") && matches("a.b", "a.b") && !matches("a.b", "axb"));
        assert_eq!(rel_for_glob("D:\\Repo\\", "d:/repo/x/y.rs"), "x/y.rs");
        let source = "// claude-kit-ignore-start magic\nx\n// claude-kit-ignore-end\ny // claude-kit-ignore magic, other\n# claude-kit-ignore-line all\nz";
        let found = marker_excluded_lines(source, "magic");
        assert_eq!((found.whole_file, found.lines.into_iter().collect::<Vec<_>>()), (false, vec![2, 4, 6]));
        assert!(marker_excluded_lines("-- claude-kit-ignore-file magic\u{2014}why", "magic").whole_file);
    }
}
