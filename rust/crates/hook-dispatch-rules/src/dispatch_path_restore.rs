//! The `path-restore` check of the dispatch gate (hooks/dispatch-path-restore.mjs).

use kit_base::jstext;

use crate::js::re;

pub const PATH_RESTORE_CHECK: &str = "path-restore";

/// `git restore --source` naming anything other than bare HEAD.
fn restores_revision(text: &str) -> bool {
    let command = re!(r"(?i)\bgit\s+restore\b[^\n]{0,60}$");
    re!(r"(?i)--source[= ]").find_iter(text).any(|source| {
        let rest = text[source.end()..].trim_start_matches(jstext::is_space);
        let bare_head = rest.get(..4).is_some_and(|head| head.eq_ignore_ascii_case("HEAD"))
            && !rest[4..].chars().next().is_some_and(|c| matches!(c, '~' | '^' | '_') || c.is_ascii_alphanumeric());
        !rest.is_empty() && !bare_head && command.is_match(&text[..source.start()])
    })
}

pub fn path_restore_block(prompt: &str, footer: &str) -> Option<String> {
    if re!(r"(?i)\brestore-tree\b").is_match(prompt) {
        return None;
    }
    let text = re!(r"(?i)\b(?:never|don'?t|do not|must not|not|instead of|rather than)\b[^.\n]{0,100}").replace_all(prompt, " ");
    let checkout = re!(r"(?i)\bgit\s+checkout\s+(?:[0-9a-f]{7,40}|<[^>\n]*(?:sha|rev|commit|hash|tag)[^>\n]*>)\s+--\s");
    if !checkout.is_match(&text) && !restores_revision(&text) {
        return None;
    }
    Some(
        [
            "BLOCKED: this brief tells the agent to put paths back to an older revision with raw git (git checkout <rev> -- <dir>, git restore --source).",
            "  That copies the old files and never removes the ones the revision lacks: each run leaves untracked stray source, and the delete gate",
            "  forbids a subagent to remove it (KIT-T1340).",
            "",
            "The sanctioned form is the kit verb restore-tree, on PATH like q:",
            "  restore-tree <rev> <dir> [<dir> ...]     the directories as <rev> had them, the files <rev> lacks removed",
            "  restore-tree --back <dir> [<dir> ...]    the directories at HEAD again, the strays removed",
            "It refuses, changing nothing, when an uncommitted change would be lost. Fix: name restore-tree in the brief instead of the raw git call.",
            "",
            footer,
        ]
        .join("\n"),
    )
}
