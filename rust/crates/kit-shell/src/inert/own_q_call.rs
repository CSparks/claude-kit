//! Whether a shell segment is a plain `node <path> ...` of this kit's own q script, so that its quoted search patterns
//! are read as data: no node flag before the script, no substitution and no redirect but `2>&1`.

use std::sync::LazyLock;

use kit_base::jspath::{join, Style};

use super::kit_led::KitCall;
use crate::js::SPACE_CLASS;
use crate::lands_outside_repo::real_path;
use crate::shell_segments::to_path;

fn pattern(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(&source.replace("{S}", SPACE_CLASS))
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static NODE_THEN_SCRIPT: LazyLock<fancy_regex::Regex> = LazyLock::new(|| pattern(r"^[{S}]*node[{S}]+(?!-)"));
static SINGLE_QUOTED: LazyLock<fancy_regex::Regex> = LazyLock::new(|| pattern(r"'[^']*'"));
static DOUBLE_QUOTED: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| pattern(r#""(?:[^"\\]|\\[^\n\r\x{2028}\x{2029}])*""#));
static MERGED_STREAMS: LazyLock<fancy_regex::Regex> = LazyLock::new(|| pattern(r"(?<=[{S}])2>&1(?=[{S}]|$)"));

fn plain_call(segment: &str) -> bool {
    if !NODE_THEN_SCRIPT.is_match(segment).unwrap_or(false) {
        return false;
    }
    let expanded = SINGLE_QUOTED.replace_all(segment, " ");
    if expanded.contains('`') || expanded.contains("$(") {
        return false;
    }
    let bare = DOUBLE_QUOTED.replace_all(&expanded, " ");
    !MERGED_STREAMS.replace_all(&bare, " ").contains(['<', '>'])
}

/// `segment` from its command word on, `script` the path node was given.
pub fn own_q_call(segment: &str, script: &str, call: &KitCall) -> bool {
    if !plain_call(segment) {
        return false;
    }
    let own = join(Style::native(), &[call.kit_root, "scripts", "q.mjs"]);
    real_path(call.cwd, &to_path(script, call.env)).to_lowercase() == real_path(call.cwd, &own).to_lowercase()
}
