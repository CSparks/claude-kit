//! A `touch` that changes only a modification time: no content is authored, so the source-write gate lets it pass for a
//! file that exists. Strict allowlist, fail-closed like the copy reader.

use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use regex::Regex;

use super::pattern;
use super::shell_copy_target::{is_option, tokenize};
use crate::shell_segments::to_path;

const VALUE_SHORT: [&str; 3] = ["-d", "-t", "-r"];
const VALUE_LONG: [&str; 2] = ["--date", "--reference"];
const NO_CREATE_LONG: &str = "--no-create";

static FLAG_CLUSTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[amc]+$"));
static JOINED_LONG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--(?:date|reference)=[^\n\r\u{2028}\u{2029}]+$"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touch {
    /// The paths touch may create or stamp.
    pub files: Vec<String>,
    /// -c or --no-create: a missing file is left missing.
    pub no_create: bool,
}

/// The touched files, or `None` for any token outside the allowlist.
pub fn touch_targets(args: &str, powershell: bool) -> Option<Touch> {
    let (tokens, open) = tokenize(args, powershell);
    if open || tokens.iter().any(|t| t.impure) {
        return None;
    }
    let mut files = Vec::new();
    let mut no_create = false;
    let mut rest = tokens.iter();
    while let Some(token) = rest.next() {
        if !is_option(token) {
            files.push(token.v.clone());
            continue;
        }
        if token.quoted {
            return None;
        }
        let option = token.v.as_str();
        // The option's value is the next token, taken as a whole: a value that itself starts with a dash is refused.
        if VALUE_SHORT.contains(&option) || VALUE_LONG.contains(&option) {
            let value = rest.next()?;
            if is_option(value) {
                return None;
            }
        } else if option == NO_CREATE_LONG || (FLAG_CLUSTER.is_match(option) && option.contains('c')) {
            no_create = true;
        } else if !JOINED_LONG.is_match(option) && !FLAG_CLUSTER.is_match(option) {
            return None;
        }
    }
    (!files.is_empty()).then_some(Touch { files, no_create })
}

/// The gate's verdict on a hit tagged mtime-only: lifted when the file exists, or -c creates nothing.
pub fn touch_lifted(no_create: Option<bool>, path: &str, cwd: &str, env: &Env) -> bool {
    let Some(no_create) = no_create else { return false };
    no_create || std::path::Path::new(&resolve(Style::native(), cwd, &[&to_path(path, env)])).exists()
}
