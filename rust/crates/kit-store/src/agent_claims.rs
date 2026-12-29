//! One file, one writer, across every live agent of a checkout (hooks/lib/agent-claims.mjs).

use kit_base::Env;
use serde_json::Value;

use crate::checkout_holder::{Entry, Holders};
use crate::session_overlap::{committed_since, still_dirty};

const MAIN_THREAD: &str = "the main thread";

fn text<'a>(entry: &'a Entry, key: &str) -> &'a str {
    entry.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The HEAD recorded with the claimant's claim on `rel`, None when it has no such claim.
fn claim_head<'a>(claimant: &'a Entry, rel: &str) -> Option<&'a str> {
    claimant.get("claims")?.as_object()?.get(rel).map(|head| head.as_str().unwrap_or(""))
}

/// Is the claimant this writer: by agent id for a subagent, by session for the main thread.
pub fn same_writer(claimant: &Entry, session: &str, agent: &str) -> bool {
    if agent.is_empty() {
        text(claimant, "agent").is_empty() && text(claimant, "session") == session
    } else {
        text(claimant, "agent") == agent
    }
}

/// Does this subagent itself hold an uncommitted claim on `rel`, under any session id.
pub fn own_standing_claim(claimants: &[Entry], tree: &str, agent: &str, rel: &str, env: &Env) -> bool {
    if agent.is_empty() {
        return false;
    }
    claimants.iter().filter(|c| text(c, "agent") == agent).any(|c| claim_head(c, rel).is_some_and(|head| !committed_since(tree, rel, head, env)))
}

/// Other live writers whose standing claim covers `rel`. An unreadable claim registry is an error, never "no claim".
pub fn claim_conflicts(holders: &Holders, tree: &str, session: &str, agent: &str, rel: &str, now_ms: i64, env: &Env) -> std::io::Result<Vec<Entry>> {
    claim_conflicts_while(holders, tree, session, agent, rel, now_ms, env, &|_| false)
}

/// `claim_conflicts`, where a claimant `writing` answers for counts while the file is still clean: its write is on its way.
#[allow(clippy::too_many_arguments)]
pub fn claim_conflicts_while(holders: &Holders, tree: &str, session: &str, agent: &str, rel: &str, now_ms: i64, env: &Env, writing: &dyn Fn(&Entry) -> bool) -> std::io::Result<Vec<Entry>> {
    if holders.never_written() {
        return Ok(Vec::new());
    }
    let claimants = holders.live_claimants(tree, now_ms, true)?;
    // A committed claim is void whether or not the file is dirty, so history is asked first.
    let mut standing: Vec<Entry> = claimants
        .into_iter()
        .filter(|c| !same_writer(c, session, agent) && claim_head(c, rel).is_some_and(|head| !committed_since(tree, rel, head, env)))
        .collect();
    if !standing.is_empty() && !still_dirty(tree, &[rel.to_string()], env).contains(rel) {
        standing.retain(|c| writing(c));
    }
    Ok(standing)
}

/// "agent <id> (<label>) of session <s>" or "the main thread of session <s>".
pub fn describe_writer(claimant: &Entry) -> String {
    let (agent, label) = (text(claimant, "agent"), text(claimant, "label"));
    let who = if agent.is_empty() {
        MAIN_THREAD.to_string()
    } else if label.is_empty() {
        format!("agent {agent}")
    } else {
        format!("agent {agent} ({label})")
    };
    format!("{who} of session {}", text(claimant, "session"))
}

/// The block message, naming each other writer.
pub fn claim_message(rel: &str, tree: &str, claimants: &[Entry], footer: &str, main_thread: bool) -> String {
    let writers: Vec<String> = claimants.iter().map(describe_writer).collect();
    let mut lines = vec![
        format!("BLOCKED: {} changed {rel} and has not committed it (KIT-T1114).", writers.join(" and ")),
        format!("  tree: {tree}"),
        String::new(),
        "Two writers on one file lose work. Edit another file, or wait until that writer commits this one, releases it or stops;".to_string(),
        "a writer on other files is never in your way. Your own files always pass.".to_string(),
        format!("That writer, when its change there is finished, lets the file go without ending its run: `claims --done \"{tree}/{rel}\"`, sent as a command of its own."),
    ];
    if main_thread {
        lines.push("If that writer is dead (killed by an API error: no stop event), release its claims with `claims --release <agent id> --reason \"<why>\"`".to_string());
        lines.push("(refused for an agent that wrote in the last 5 minutes).".to_string());
    }
    lines.push(String::new());
    lines.push(footer.to_string());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(value: Value) -> Entry {
        value.as_object().cloned().expect("object")
    }

    #[test]
    fn a_subagent_is_its_id_and_the_main_thread_its_session() {
        let sub = entry(json!({ "session": "s1", "agent": "a1", "label": "build" }));
        let main = entry(json!({ "session": "s1" }));
        assert!(same_writer(&sub, "other", "a1"));
        assert!(!same_writer(&sub, "s1", ""));
        assert!(same_writer(&main, "s1", ""));
        assert!(!same_writer(&main, "s1", "a1"));
        assert_eq!(describe_writer(&sub), "agent a1 (build) of session s1");
        assert_eq!(describe_writer(&main), "the main thread of session s1");
        let message = claim_message("a.rs", "/t", &[sub, main], "foot", false);
        assert!(message.starts_with("BLOCKED: agent a1 (build) of session s1 and the main thread of session s1 changed a.rs"));
        assert!(message.ends_with("`claims --done \"/t/a.rs\"`, sent as a command of its own.\n\nfoot"), "{message}");
    }

    #[test]
    fn an_unreadable_claim_registry_is_an_error_and_an_absent_one_is_empty() {
        let dir = std::env::temp_dir().join(format!("kit-claims-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let env = Env::from_process();
        let holders = Holders { dir: dir.to_string_lossy().into_owned() };
        assert_eq!(claim_conflicts(&holders, "/t", "s", "", "a.rs", 0, &env).expect("no registry yet").len(), 0);
        std::fs::create_dir_all(&dir).expect("fixture folder");
        // A claim entry that is no JSON cannot be read as "no claim".
        holders.claim_file(&crate::checkout_holder::Claim { tree: "/t", session: "other", rel: "a.rs", now_ms: 0, ..Default::default() });
        let entries = std::fs::read_dir(&dir).expect("registry").flatten().map(|e| e.path()).collect::<Vec<_>>();
        let mut broken = 0;
        let mut left = entries;
        while let Some(path) = left.pop() {
            if path.is_dir() {
                left.extend(std::fs::read_dir(&path).expect("registry folder").flatten().map(|e| e.path()));
            } else if path.to_string_lossy().ends_with(".json") {
                std::fs::write(&path, "{half").expect("fixture file");
                broken += 1;
            }
        }
        assert!(broken > 0);
        assert!(claim_conflicts(&holders, "/t", "s", "", "a.rs", 0, &env).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
