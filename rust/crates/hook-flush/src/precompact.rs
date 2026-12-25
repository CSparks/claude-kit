//! What the agent is told before a compaction: what to save, and what still rests in the inbox.

use hook_core::Call;
use hook_reply_rules::stop::or_empty;
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::cache::{project_items, say_once, Query, Unavailable};
use kit_store::dispatch::ruling_messages::stale_warning;

use crate::rulings;

const INBOX_LISTED: usize = 10;

/// The names of the notes waiting directly in the inbox.
fn pending(call: &Call, root: &str) -> Result<Vec<String>, Unavailable> {
    let items = or_empty(&call.env, root, project_items(&call.env, root, Query { stores: &["inbox"], ..Query::default() }))?;
    let names = items.into_iter().filter_map(|(item, _)| item.file.strip_prefix("inbox/").map(str::to_string));
    Ok(names.filter(|name| !name.contains('/') && name.ends_with(".md") && !name.to_ascii_uppercase().starts_with("README")).collect())
}

fn inbox_note(call: &Call, root: &str) -> String {
    let session = call.payload.session_id();
    let unchecked = |why: Unavailable| say_once(&call.env, session, &why).map(|said| format!("\n- {}", said.trim_end())).unwrap_or_default();
    let mut note = match pending(call, root) {
        Ok(names) if names.is_empty() => String::new(),
        Ok(names) => {
            let listed: Vec<String> = names.iter().take(INBOX_LISTED).map(|name| format!("    .ai/inbox/{name}")).collect();
            format!("\n- {} UN-TRIAGED inbox item(s) — drain (triage) or they vanish at the boundary:\n{}", names.len(), listed.join("\n"))
        }
        Err(why) => unchecked(why),
    };
    match rulings::unpromoted(call, root) {
        Ok(found) if !found.is_empty() => note.push_str(&format!("\n{}", stale_warning(&found))),
        _ => {}
    }
    note
}

pub fn reminder(call: &Call, root: &str) -> String {
    let asked = |args: &[&str]| {
        let answer = git(&[&["-C", root][..], args].concat(), &call.cwd, &call.env);
        Some(jstext::trim(&answer).to_string()).filter(|text| !text.is_empty()).unwrap_or_else(|| "none".to_string())
    };
    let head = asked(&["rev-parse", "--short", "HEAD"]);
    let branch = asked(&["rev-parse", "--abbrev-ref", "HEAD"]);
    let ai = |name: &str| jspath::join(Style::native(), &[root, ".ai", name]);
    format!(
        "=== COMPACTION IMMINENT — flush before detail is lost ===
The on-disk record survives this, not the conversation. Before continuing:
- Decisions/directives from this session -> t decide --file <draft.md> (one decision each)
- Working state + next steps (verbatim commands/paths) -> t session \"<state + next steps>\" or --file <draft.md> (adds a dated line under the top of {session}; deletes nothing, the previous file is backed up; only --replace --file rewrites it whole)
- In-flight delegated agents -> recorded in {agents} (orient replays them)
- Work in flight -> the plan-of-record / its ticket{inbox}
After compaction, trust .ai/ + git ({branch}@{head}) over the summary.
=========================================================
",
        session = ai("SESSION.md"),
        agents = ai("agents.jsonl"),
        inbox = inbox_note(call, root)
    )
}
