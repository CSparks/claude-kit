//! `q gates agent --draft <file.json>`: every check an Agent call meets, the difficulty tag its scores give, and the tags
//! each failing check needs.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use hook_core::Check;
use kit_base::jspath::{self, Style};
use kit_base::private_dir::{private_dir, write_exclusive};
use kit_base::{jstext, Env};
use kit_store::command::{Answer, FAILED};
use kit_store::difficulty::{assess_fields, parse_difficulty, split_reason};
use kit_store::dispatch::dispatch_outcomes::family_of;
use serde_json::{json, Map, Value};

use crate::judge::{event, refusal, verdicts, warnings, Verdicts};
use crate::place::{current_transcript, named_project, project_at, session_of};
use crate::reply::missing_store;
use crate::skeleton::skeleton_lines;
use crate::{failed, refused, Dry};

const GUARD: &dyn Check = hook_dispatch_guard::CHECK;
const LABEL: &dyn Check = hook_dispatch_label::CHECK;
const INPUT_FIELDS: [&str; 4] = ["description", "prompt", "model", "subagent_type"];
/// The difficulty check holds a draft to its rule whatever the session's age; the live one warns a session older than it.
const ENFORCED: (&str, &str) = ("CLAUDE_KIT_DIFFICULTY_SINCE", "1970-01-01T00:00:00Z");
const STUB_FOLDER: &str = "dry-transcripts";
const STUB_ROW: &str =r#"{"type":"user","timestamp":"2026-01-01T00:00:00.000Z","message":{"role":"user","content":"dry run"}}"#;

/// A transcript that only dates a session, for a folder no session ran in. It goes with the value.
struct Stub {
    file: String,
}

impl Stub {
    fn write(env: &Env) -> Result<Stub, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = private_dir(STUB_FOLDER, env);
        if folder.is_empty() {
            return Err("no folder of this user alone to keep a stand-in transcript in".to_string());
        }
        let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |at| at.as_nanos());
        let name = format!("dry-run-{}-{at}-{}.jsonl", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let file = jspath::join(Style::native(), &[&folder, &name]);
        if !write_exclusive(&file, &format!("{STUB_ROW}\n")) {
            return Err(format!("{file} could not be made as a new file"));
        }
        Ok(Stub { file })
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn judged(dry: &Dry, dir: &str, input: &Value, transcript: &str) -> Result<Verdicts, String> {
    let known = if transcript.is_empty() { current_transcript(&dry.env, dir) } else { transcript.to_string() };
    let stub = if known.is_empty() { Some(Stub::write(&dry.env)?) } else { None };
    let path = stub.as_ref().map_or(known.as_str(), |stub| &stub.file);
    let payload = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Agent",
        "session_id": session_of(path),
        "transcript_path": path,
        "cwd": dir,
        "tool_input": input,
    });
    let mut run = verdicts(&[GUARD, LABEL], &event(dry, dir, payload, &[ENFORCED])?);
    // The guard's refusal holds the label check's findings.
    if run.blocks.iter().any(|block| block.gate == GUARD.name()) {
        run.blocks.retain(|block| block.gate != LABEL.name());
    }
    Ok(run)
}

fn field_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => jstext::number_text(number.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// The tag the six scores give, and what in the brief disagrees with it. The second is the tag alone, "" when there is none.
fn difficulty(draft: &Value, prompt: &str) -> (Vec<String>, String) {
    let text = |key: &str| draft.get(key).and_then(Value::as_str).unwrap_or("");
    let found = parse_difficulty(prompt).or_else(|| parse_difficulty(text("description")));
    let given = draft.get("difficulty").and_then(Value::as_object).map(|fields| fields.iter().map(|(name, value)| (name.clone(), field_text(value))).collect());
    let Some(fields) = given.or_else(|| found.as_ref().map(|found| found.fields.clone())) else { return Default::default() };
    let assessed = assess_fields(&fields.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect::<Vec<_>>());
    if assessed.tag.is_empty() {
        return (vec![format!("DIFFICULTY: the six fields do not give a tier yet: {}.", assessed.problems.join("; "))], String::new());
    }
    let mut lines = vec![
        format!("DIFFICULTY: the scores sum to {}, which is {} (family {}). Paste-ready tag:", assessed.sum, assessed.tier, assessed.family),
        format!("  {}", assessed.tag),
    ];
    if let Some(found) = found.filter(|found| found.tier != assessed.tier) {
        let said = if found.tier.is_empty() { "(no tier)" } else { &found.tier };
        lines.push(format!("  The tag in this brief says {said}: replace it with the one above."));
    }
    let model = jstext::trim(text("model"));
    if !model.is_empty() && family_of(model) != assessed.family {
        lines.push(format!("  The model must be {}, not {model} (or add [model-override: <reason>]).", assessed.family));
    }
    let split = split_reason(parse_difficulty(&assessed.tag).as_ref(), prompt);
    if !split.is_empty() {
        lines.push(format!("  Split first: {split}."));
    }
    (lines, assessed.tag)
}

fn section(lines: &[String]) -> String {
    if lines.is_empty() { String::new() } else { format!("{}\n", lines.join("\n")) }
}

pub fn draft(dry: &Dry, file: &str, transcript: &str) -> Answer {
    let text = match dry.text(file) {
        Ok(text) => text,
        Err(why) => return failed(format!("q gates agent --draft: cannot read {file} ({why})")),
    };
    let draft: Value = match serde_json::from_str(&text) {
        Ok(draft) => draft,
        Err(why) => return failed(format!("q gates agent --draft: cannot read {file} as JSON ({why}). Give {{ \"description\": \"...\", \"prompt\": \"...\", \"model\": \"sonnet\", \"subagent_type\": \"...\" }}")),
    };
    let Some(prompt) = draft.get("prompt").and_then(Value::as_str).filter(|prompt| !jstext::trim(prompt).is_empty()) else {
        return failed("q gates agent --draft: the file holds no \"prompt\"".to_string());
    };
    let description = draft.get("description").and_then(Value::as_str).unwrap_or("");
    let here = project_at(&dry.env, &dry.dir).is_some();
    let elsewhere = if here { None } else { named_project(&dry.env, &format!("{description}\n{prompt}")) };
    let mut out = match &elsewhere {
        Some(root) => format!("NOTE: no project store at {}: judged as a call made in {root}, the project the brief names. Add --root <project dir> to judge another.\n", dry.dir),
        None if here => String::new(),
        None => missing_store(&dry.dir),
    };
    let input: Map<String, Value> = INPUT_FIELDS.iter().filter_map(|key| Some((key.to_string(), draft.get(*key)?.clone()))).collect();
    let run = match judged(dry, elsewhere.as_deref().unwrap_or(&dry.dir), &Value::Object(input), transcript) {
        Ok(run) => run,
        Err(why) => return failed(format!("q gates agent --draft: {why}")),
    };
    let has_project = here || elsewhere.is_some();
    let (difficulty, tag) = difficulty(&draft, prompt);
    let texts: Vec<&str> = run.blocks.iter().chain(&run.notes).map(|said| said.text.as_str()).collect();
    out += &match (run.blocks.is_empty(), has_project) {
        (false, _) => refusal("dispatch", &run.blocks),
        (true, true) => "PASS: every dispatch check accepts this call.\n".to_string(),
        (true, false) => "NOT JUDGED: the checks that need a project store ran on none, so the live hook may still refuse this call.\n".to_string(),
    };
    out += &warnings(&run.notes);
    out += &section(&difficulty);
    out += &section(&skeleton_lines(&texts, &tag));
    if !run.blocks.is_empty() {
        return refused(out);
    }
    Answer { stdout: out, code: if has_project { 0 } else { FAILED }, ..Answer::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn the_stand_in_transcript_is_new_private_and_gone_afterwards() {
        let temp = TempDir::new("gates-stub");
        let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", temp.path("state").as_str()), ("TEMP", temp.path("temp").as_str()), ("TMPDIR", temp.path("temp").as_str())]);
        let (first, second) = (Stub::write(&env).unwrap(), Stub::write(&env).unwrap());
        let folder = std::path::PathBuf::from(temp.path("state")).join(STUB_FOLDER);
        assert!(first.file != second.file && std::path::Path::new(&first.file).parent() == Some(folder.as_path()));
        assert_eq!(std::fs::read_to_string(&first.file).unwrap(), format!("{STUB_ROW}\n"));
        drop((first, second));
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
        assert!(!std::path::Path::new(&temp.path("temp")).exists());
    }

    #[test]
    fn the_scores_of_a_brief_give_its_tag() {
        let brief = json!({ "model": "opus", "prompt": "Fix it. [difficulty: automation; systems=2 root=area proof=numeric ref=yes coupling=own context=m]" });
        let (lines, tag) = difficulty(&brief, brief["prompt"].as_str().unwrap());
        assert_eq!(tag, "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]");
        assert_eq!(lines[0], "DIFFICULTY: the scores sum to 3, which is medium (family sonnet). Paste-ready tag:");
        assert_eq!(lines[2..], ["  The tag in this brief says automation: replace it with the one above.", "  The model must be sonnet, not opus (or add [model-override: <reason>])."]);
        let part = json!({ "difficulty": { "systems": 2 } });
        assert!(difficulty(&part, "").0[0].contains("root= is missing"));
        assert_eq!(difficulty(&json!({}), "no tag"), (Vec::new(), String::new()));
    }
}
