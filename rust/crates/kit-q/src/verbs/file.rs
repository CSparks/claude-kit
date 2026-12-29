//! `q file`: the paths that hold a text or match a glob, shortest first.

use regex::{Regex, RegexBuilder};

use super::{by_name, default_kinds, Search, TICKET};
use crate::filter::{is_glob, keep};
use crate::row::Row;
use crate::text::units;
use crate::{Rows, Stop};

/// The glob of a path: `**/` also stands for no folder at all, and a lone `*` crosses `/`.
fn glob_pattern(glob: &str) -> String {
    let part = |part: &str| -> String {
        let one = |c: char| match c {
            '*' => "(?s:.)*".to_string(),
            '?' => "(?s:.)".to_string(),
            _ => regex::escape(&c.to_string()),
        };
        part.chars().map(one).collect()
    };
    format!("^{}$", glob.split("**/").map(part).collect::<Vec<_>>().join("(?:.*/)?"))
}

fn pattern(text: &str) -> Result<Regex, Stop> {
    let source = if is_glob(text) { glob_pattern(text) } else { regex::escape(text) };
    RegexBuilder::new(&source).case_insensitive(true).build().map_err(Stop::message)
}

fn row(loc: &str, kind: &str, lang: String) -> Row {
    Row::new(vec![("loc", loc.to_string()), ("kind", kind.to_string()), ("lang", lang)])
}

pub fn rows(search: &Search) -> Rows {
    let flags = search.flags;
    let index = search.indexes.of(search.ctx, search.source, search.root, true)?;
    let pattern = pattern(search.text)?;
    let kinds = flags.kinds.clone().unwrap_or_else(|| default_kinds().into_iter().chain([TICKET.to_string()]).collect());
    let mut found = keep(&index.files, flags, &kinds);
    found.retain(|file| pattern.is_match(&file.rel) || pattern.is_match(file.rel.rsplit('/').next().unwrap_or_default()));
    found.sort_by(|a, b| units(&a.rel).cmp(&units(&b.rel)).then_with(|| by_name(&a.rel, &b.rel)));
    let kept = flags.kept(found.len());
    let more = found.len() - kept;
    let mut out: Vec<Row> = found.iter().take(kept).map(|file| row(&file.rel, &file.kind, file.lang.clone())).collect();
    if more > 0 {
        out.push(row("", "", format!("+{more} more — --limit 0 for all")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glob_matches_the_whole_path_whatever_its_case() {
        let matches = |glob: &str, path: &str| pattern(glob).unwrap().is_match(path);
        assert!(matches("**/hooks/*.mjs", "hooks/a.mjs") && matches("**/hooks/*.mjs", "x/Hooks/b/c.mjs"));
        assert!(!matches("hooks/*.mjs", "x/hooks/a.mjs") && matches("a?c", "abc") && matches("a.b", "xA.By"));
    }
}
