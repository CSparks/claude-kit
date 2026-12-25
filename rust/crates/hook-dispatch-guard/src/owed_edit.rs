//! `dispatch-owed-edit` (hooks/dispatch-owed-edit.mjs): a brief that leaves a file to another session and asks for text
//! meant for that file is told to open a ticket for the owed edit. A warning.

use crate::text::pattern;

pub(crate) const OWED_EDIT_CHECK: &str = "dispatch-owed-edit";

fn left_to_another(brief: &str) -> bool {
    pattern!(concat!(
        r"(?i)(?-u:\b)(?:reserv[A-Za-z0-9_]+|belongs?|owned)(?-u:\b)[^.\n]{0,80}(?-u:\b)(?:another|other|a different|the peer|peer) session(?-u:\b)",
        r"|(?-u:\b)(?:another|other|a different|the peer|peer) session(?:'s(?-u:\b)|[{S}]+(?:owns|holds|reserves|has)(?-u:\b))"
    ))
    .is_match(brief)
}

fn text_for_it(brief: &str) -> bool {
    pattern!(r"(?i)(?-u:\b)(?:draft|propose|prepare|write|put|list)(?-u:\b)[^.\n]{0,80}(?-u:\b)(?:rows?|entr(?:y|ies)|wording|(?:lines?|text|paragraph|section)[{S}]+(?:for|to[{S}]+(?:add|go|carry)))(?-u:\b)")
        .is_match(brief)
}

pub(crate) fn owed_edit_warning(prompt: &str) -> Option<String> {
    (left_to_another(prompt) && text_for_it(prompt)).then(|| {
        "NOTE: this brief leaves a file to another session and asks for text meant for it (KIT-T2192). File the owed edit as an open ticket now, check with ListAgents that the owning session is alive, and ask Chris who makes the edit if it is not.".to_string()
    })
}
