//! What the reconciler verifies before it names a step (hooks/lib/handback-landed.mjs).

use std::path::Path;

use kit_base::exec::git_try;
use kit_base::Env;
use kit_store::dispatch::Row;
use kit_store::subagent_transcript::{claude_home, in_session};
use serde_json::Value;

use crate::successor::ticket_text;

const SHORT_SHA: usize = 7;

/// A SendMessage from this session can reach the agent: its transcript belongs to the session.
pub fn resumable(row: &Row, session_id: &str, env: &Env) -> bool {
    if session_id.is_empty() {
        return false;
    }
    let transcript = row.get("outputFile").and_then(Value::as_str).unwrap_or("");
    (!transcript.is_empty() && transcript.contains(session_id) && Path::new(transcript).exists())
        || in_session(&Value::Object(row.clone()), session_id, &claude_home(env))
}

/// The commit is an ancestor of HEAD and recorded in the ticket file. Starts one git.
pub fn landed_on_main(root: &str, ticket: &str, sha: &str, env: &Env) -> Result<bool, String> {
    if sha.is_empty() || ticket.is_empty() || !git_try(&["-C", root, "merge-base", "--is-ancestor", sha, "HEAD"], root, env).ok {
        return Ok(false);
    }
    let short: String = sha.chars().take(SHORT_SHA).collect();
    Ok(ticket_text(env, root, ticket)?.unwrap_or_default().contains(&short))
}
