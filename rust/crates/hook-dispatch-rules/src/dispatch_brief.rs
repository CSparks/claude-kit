//! The `brief-grounded` check of the dispatch gate (hooks/dispatch-brief.mjs).

use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::dispatch::ticket_store::ticket_meta;
use kit_store::frameworks::cap_routing::Project;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::tickets::gate_tokens::{MAINTAINER_WORDS, REUSES};

use crate::context::Dispatch;
use crate::js::{head16, re, tail16};

pub const BRIEF_CHECK: &str = "brief-grounded";
const CHECKED_TYPES: [&str; 2] = ["feature", "request"];
const TITLE_CHARS: usize = 80;
const LEAD_CHARS: usize = 80;

/// Does the title name a variant of an existing feature.
pub fn is_variant(title: &str) -> bool {
    re!(r"(?i)\b(?:variants?|class(?:es)?|modes?|kinds?|types?|flavou?rs?|versions?|another|extra|additional|more|higher|lower|bigger|smaller|faster|slower|like|same|similar|also)\b").is_match(title)
}

/// An id written as test-fixture data is not a ticket the brief builds.
fn fixture_only(prompt: &str, id: &str) -> bool {
    let lead_in = re!(r"(?i)\b(?:test[- ])?fixtures?\b[^\n.;]{0,60}$");
    let mut spots = re!(r"\b[A-Z][A-Z0-9]*-T\d{1,4}\b").find_iter(prompt).filter(|m| m.as_str() == id).peekable();
    spots.peek().is_some()
        && spots.all(|m| {
            let lead = tail16(&prompt[..m.start()], LEAD_CHARS);
            lead_in.is_match(lead.rsplit('\n').next().unwrap_or(""))
        })
}

/// `projects` is the registered project table tickets are looked up in.
pub fn brief_block(call: &Dispatch, projects: &[Project], footer: &str) -> Option<String> {
    if read_only_dispatch(&call.definitions(), call.root, call.agent_type(), call.prompt) {
        return None;
    }
    let has_words = MAINTAINER_WORDS.is_in(call.prompt);
    let has_reuses = REUSES.is_in(call.prompt);
    let mut found = Vec::new();
    for id in tickets_cited(call.prompt) {
        if fixture_only(call.prompt, &id) {
            continue;
        }
        let Some(meta) = ticket_meta(call.env, call.root, &id, projects) else { continue };
        if !CHECKED_TYPES.contains(&meta.kind.as_str()) {
            continue;
        }
        let mut needs = Vec::new();
        if !has_words {
            needs.push("[maintainer-words: \"<his sentence>\"]");
        }
        if is_variant(&meta.title) && !has_reuses {
            needs.push("[reuses: <existing mechanism>]");
        }
        if !needs.is_empty() {
            found.push(format!("  {id} ({}: {}) needs {}", meta.kind, head16(&meta.title, TITLE_CHARS), needs.join(" and ")));
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut lines = vec!["BLOCKED: this brief builds a feature or request without grounding it in the maintainer's words (KIT-T703).".to_string()];
    lines.extend(found);
    lines.extend(
        [
            "",
            "A brief that restates the ask in its own words adds scope the maintainer never asked for. DE-T195 asked for an MX track class with",
            "higher hills and jumps; the brief invented a separate MX layout path when the stadium layout generator should have been reused.",
            "",
            "Fix: quote the maintainer's sentence in [maintainer-words: \"...\"]. When the ticket is a variant of an existing feature, name the",
            "mechanism it reuses in [reuses: <mechanism>], or [reuses: none: <why nothing existing fits>].",
            "",
            footer,
        ]
        .map(str::to_string),
    );
    Some(lines.join("\n"))
}
