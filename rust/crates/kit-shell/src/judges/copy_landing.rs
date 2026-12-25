//! Whether a cp or mv can write a hand-authored source file of the repo (hooks/lib/copy-landing.mjs): true only for
//! plain single files in the proven form, on a line with no cd, every landing free of a `..` segment and resolving, links
//! followed, under the repo's target/ directory or outside the repo, with neither the landing nor its nearest existing
//! parent a symlink or junction.

use std::sync::LazyLock;

use kit_base::jspath::{dirname, join, resolve, Style};
use kit_base::Env;
use regex::Regex;

use crate::js;
use crate::lands_outside_repo::real_path;
use crate::shell_segments::to_path;
use crate::targets::shell_copy_target::copy_targets;

use super::pattern;
use super::under::rest_under;

const BUILD_DIR: &str = "target";

static COPY_CALL: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"(?i)^[{s}]*(cp|mv)[{s}]+((?s:.)*)$", s = js::SPACE_CLASS)));
static MOVES_DIRECTORY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(?:^|[^A-Za-z0-9_./-])(?:cd|chdir|pushd|popd|Set-Location|sl)(?:$|[^A-Za-z0-9_./-])")
});
static PARENT_SEGMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\\/])\.\.(?:[\\/]|$)"));

/// Where the hook runs and what it judges against.
#[derive(Clone, Copy)]
pub struct Landing<'a> {
    pub root: &'a str,
    /// The whole command line the call stands in.
    pub line: &'a str,
    /// The directory the hook runs in.
    pub cwd: &'a str,
    pub env: &'a Env,
}

fn is_link(path: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn nearest_existing(path: &str) -> String {
    let style = Style::native();
    let mut at = path.to_string();
    while std::fs::symlink_metadata(&at).is_err() {
        let up = dirname(style, &at);
        if up == at {
            break;
        }
        at = up;
    }
    at
}

fn lands_in_build_output(path: &str, call: &Landing) -> bool {
    let style = Style::native();
    let base = real_path(call.cwd, call.root);
    let absolute = resolve(style, call.cwd, &[&to_path(path, call.env)]);
    if is_link(&absolute) || is_link(&nearest_existing(&absolute)) {
        return false;
    }
    let real = real_path(call.cwd, &absolute);
    rest_under(&base, &real).is_none() || rest_under(&join(style, &[&base, BUILD_DIR]), &real).is_some()
}

pub fn copies_no_source(text: &str, call: &Landing) -> bool {
    let Some(found) = COPY_CALL.captures(text) else { return false };
    if call.root.is_empty() || MOVES_DIRECTORY.is_match(call.line) {
        return false;
    }
    let (tool, args) = (found.get(1).map_or("", |m| m.as_str()), found.get(2).map_or("", |m| m.as_str()));
    let Some(proven) = copy_targets(tool, args).proven else { return false };
    if proven.recursive || proven.sources.iter().any(|source| source.contains(['*', '?', '['])) {
        return false;
    }
    proven
        .landings
        .iter()
        .chain(&proven.under)
        .chain(std::iter::once(&proven.destination))
        .chain(proven.directory.as_ref())
        .filter(|path| !path.is_empty())
        .all(|path| !PARENT_SEGMENT.is_match(path) && lands_in_build_output(path, call))
}
