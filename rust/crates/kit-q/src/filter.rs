//! Which files the options of a search keep, asked of the index or of a list of files.

use std::sync::LazyLock;

use kit_store::config::legacy_dir;
use kit_store::exclusions::glob_to_regexp;
use regex::Regex;
use rusqlite::types::Value;

use crate::flags::{Flags, PathTest, Tests};
use crate::index::source::File;

static TEST_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:(?:^|/)(?:tests?|__tests__|specs?)/|(?:^|/)(?:test_[^/]*|[^/]*(?:[._-](?:node)?tests?|\.spec)\.[^/.]+)$)")
        .expect("a pattern of this crate compiles")
});

pub fn is_test_path(rel: &str) -> bool {
    TEST_PATH.is_match(rel)
}

pub fn is_glob(path: &str) -> bool {
    path.contains(['*', '?'])
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn as_folder(path: &str) -> String {
    if path.ends_with('/') { path.to_string() } else { format!("{path}/") }
}

/// True for a path the glob matches; a glob without a `/` may match the file name alone.
fn glob_test(glob: &str) -> PathTest {
    let pattern = glob_to_regexp(glob);
    let by_name = !glob.contains('/');
    std::rc::Rc::new(move |rel| pattern.as_ref().is_some_and(|pattern| pattern.is_match(rel) || (by_name && pattern.is_match(file_name(rel)))))
}

/// True at or under a path.
fn under(path: &str) -> impl Fn(&str) -> bool {
    let (exact, folder) = (path.to_string(), as_folder(path));
    move |rel| rel == exact || rel.starts_with(&folder)
}

fn path_test(path: &str) -> PathTest {
    if is_glob(path) { glob_test(path) } else { std::rc::Rc::new(under(path)) }
}

/// True for a path the options leave out, `--path`, `--lang` and `--kind` apart.
pub fn excluder(flags: &Flags) -> impl Fn(&str) -> bool {
    let (dropped, kept): (Vec<&String>, Vec<&String>) = flags.globs.iter().partition(|glob| glob.starts_with('!'));
    let drops: Vec<PathTest> = flags.not_paths.iter().map(|path| path_test(path)).chain(dropped.iter().map(|glob| glob_test(&glob[1..]))).collect();
    let keeps: Vec<PathTest> = kept.iter().map(|glob| glob_test(glob)).collect();
    let only: Vec<PathTest> = flags.any_paths.iter().flatten().map(|path| path_test(path)).collect();
    let (tests, closed) = (flags.tests, flags.closed.clone());
    move |rel| {
        closed.as_ref().is_some_and(|closed| closed(rel))
            || drops.iter().any(|test| test(rel))
            || tests.is_some_and(|tests| is_test_path(rel) != (tests == Tests::Only))
            || (!keeps.is_empty() && !keeps.iter().any(|test| test(rel)))
            || (!only.is_empty() && !only.iter().any(|test| test(rel)))
    }
}

/// The files the options keep.
pub fn keep<'a>(files: &'a [File], flags: &Flags, kinds: &[String]) -> Vec<&'a File> {
    let is_dropped = excluder(flags);
    let place = flags.one_path().map(under);
    files
        .iter()
        .filter(|file| {
            kinds.contains(&file.kind)
                && flags.langs.as_ref().is_none_or(|langs| langs.contains(&file.lang))
                && place.as_ref().is_none_or(|place| place(&file.rel))
                && !is_dropped(&file.rel)
        })
        .collect()
}

/// Conditions of a query over the table `files f` and the values they ask for.
#[derive(Default)]
pub struct Conditions {
    clauses: Vec<String>,
    pub values: Vec<Value>,
}

/// `text` for a LIKE that takes `\` as its escape.
pub fn like(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

impl Conditions {
    /// The conditions `--kind`, `--lang` and one `--path` set.
    pub fn new(flags: &Flags, kinds: &[String]) -> Conditions {
        let mut all = Conditions::default();
        all.one_of("f.kind", kinds);
        if let Some(langs) = &flags.langs {
            all.one_of("f.lang", langs);
        }
        if let Some(path) = flags.one_path() {
            all.and(r"(f.path = ? OR f.path LIKE ? ESCAPE '\')", &[path.to_string(), like(&as_folder(path)) + "%"]);
        }
        all
    }

    pub fn and(&mut self, clause: &str, values: &[String]) {
        self.clauses.push(clause.to_string());
        self.values.extend(values.iter().cloned().map(Value::from));
    }

    pub fn one_of(&mut self, column: &str, values: &[String]) {
        self.and(&format!("{column} IN ({})", vec!["?"; values.len()].join(",")), values);
    }

    pub fn text(&self) -> String {
        self.clauses.join(" AND ")
    }
}

/// Keeps a repo's frozen legacy folder out of the answer unless `--legacy` or a `--path` inside it asks for it.
pub fn drop_legacy(flags: &mut Flags, root: &str) {
    let dir = legacy_dir(root);
    if dir.is_empty() || flags.legacy {
        return;
    }
    let is_inside = under(&dir);
    let asked = flags.path.iter().chain(flags.any_paths.iter().flatten()).any(|path| !path.is_empty() && is_inside(path));
    if !asked {
        flags.not_paths.push(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(flags: &Flags, paths: &[&str]) -> Vec<String> {
        let is_dropped = excluder(flags);
        paths.iter().filter(|path| !is_dropped(path)).map(|path| path.to_string()).collect()
    }

    #[test]
    fn a_test_file_is_told_by_its_folder_or_its_name() {
        for path in ["tests/a.rs", "x/__tests__/a", "test_a.py", "a_test.rs", "a.test.mjs", "a.nodetest.mjs", "a.spec.ts"] {
            assert!(is_test_path(path), "{path}");
        }
        assert!(!is_test_path("src/latest.rs") && !is_test_path("contest/a.rs"));
    }

    #[test]
    fn globs_and_paths_keep_and_drop() {
        let flags = Flags { globs: vec!["*.rs".into(), "!gen_*".into()], not_paths: vec!["old".into()], ..Flags::new() };
        assert_eq!(left(&flags, &["a/b.rs", "a/gen_b.rs", "old/b.rs", "older/b.rs", "a.md"]), ["a/b.rs", "older/b.rs"]);
        let flags = Flags { any_paths: Some(vec!["a".into(), "b/*.md".into()]), tests: Some(Tests::None), ..Flags::new() };
        assert_eq!(left(&flags, &["a/x", "ab/x", "b/c.md", "a/tests/x"]), ["a/x", "b/c.md"]);
    }

    #[test]
    fn an_underscore_in_a_path_is_no_wildcard() {
        let flags = Flags { path: Some("a_b".into()), ..Flags::new() };
        let conditions = Conditions::new(&flags, &["code".into()]);
        assert_eq!(conditions.text(), r"f.kind IN (?) AND (f.path = ? OR f.path LIKE ? ESCAPE '\')");
        assert_eq!(conditions.values[2], Value::from(r"a\_b/%".to_string()));
    }
}
