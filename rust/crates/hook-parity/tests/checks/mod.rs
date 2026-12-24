//! Three small hooks ported as checks, to drive the comparison end to end until the hooks' own ports exist:
//! `big-ask-nudge` (advisory text), `context7-ledger` (writes a file) and `workflow-gate` (refuses).

use std::fs;

use hook_parity::{Outcome, Side};
use kit_base::{jspath, jstext, paths, Clock};
use regex::Regex;
use serde_json::{json, Value};

mod triage;

fn advise(text: &str) -> Outcome {
    Outcome { stderr: text.to_string(), ..Outcome::default() }
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or("")
}

const BIG_ASK_UNITS: usize = 150;
const SCOPE_SIGNALS: &str = r"(?i)\b(redesign|architecture|migrate|new system|from scratch|overhaul|rework the|end-?to-?end|across the (?:whole|entire)|throughout the (?:whole|entire|codebase|system|app)|every service|system-?wide)\b";

pub fn big_ask_nudge(payload: &Value, side: &Side) -> Outcome {
    let prompt = text(payload, "prompt");
    let big = prompt.encode_utf16().count() >= BIG_ASK_UNITS && Regex::new(SCOPE_SIGNALS).expect("pattern").is_match(prompt);
    if !big || !paths::adopted(&paths::git_root(&side.repo, &side.env)) {
        return Outcome::default();
    }
    advise("big ask detected — engage plan → research (docs/research/) → task-loop before implementing (see /drain, /work); don't one-shot it.\n")
}

fn iso_now() -> String {
    let now = Clock::system().now_ms;
    let day = kit_base::local_date::local_date(Clock::fixed(now, 0));
    let ms = now.rem_euclid(kit_base::time::MS_PER_DAY);
    format!("{day}T{:02}:{:02}:{:02}.{:03}Z", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn context7_ledger(payload: &Value, side: &Side) -> Outcome {
    let tool = text(payload, "tool_name");
    if !Regex::new(r"(?i)^mcp__.*context7").expect("pattern").is_match(tool) {
        return Outcome::default();
    }
    let input = &payload["tool_input"];
    let pick = |keys: &[&str]| keys.iter().map(|k| jstext::trim(text(input, k))).find(|v| !v.is_empty()).unwrap_or("").to_string();
    let library = pick(&["libraryName", "libraryId", "library", "context7CompatibleLibraryID"]);
    let query = [library, pick(&["query", "topic", "prompt"])].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" | ");
    let file = side.env.get("CLAUDE_KIT_CONTEXT7_LEDGER").expect("fixture ledger");
    let row = format!("{}\n", jstext::to_json(&json!({ "ts": iso_now(), "tool": tool, "query": query })));
    fs::write(file, fs::read_to_string(file).unwrap_or_default() + &row).expect("ledger");
    let index = jspath::join(jspath::Style::native(), &[side.env.get("CLAUDE_PLUGIN_ROOT").expect("plugin"), "research", "README.md"]);
    let lower = query.to_lowercase();
    let doc = Regex::new(r"\[[^\]]*\]\(([^)]+\.md)\)").expect("pattern");
    let hit = fs::read_to_string(index).unwrap_or_default().lines().find_map(|line| {
        let cell = line.trim().strip_prefix('|')?.split('|').next()?.to_string();
        let file = doc.captures(&cell)?.get(1)?.as_str().to_string();
        let stem = file.trim_end_matches(".md").to_lowercase();
        let stem = stem.strip_prefix("lib-").unwrap_or(&stem).to_string();
        stem.split(['-', '_', '.']).any(|t| t.len() >= 3 && lower.contains(t)).then_some(file)
    });
    match hit {
        Some(file) => advise(&format!("[context7-ledger] KB already covers this: research/{file} — read it before the next metered call (KIT-D055: kit KB first, context7 last). Distil this answer back into that doc.\n")),
        None => Outcome::default(),
    }
}

/// The lint of the calls the test cases make: no comments or strings to mask.
fn unlabelled(script: &str) -> Vec<(usize, &'static str)> {
    let call = Regex::new(r"(?:^|[^\w.$])agent\s*\(([^()]*)\)").expect("pattern");
    let model = Regex::new(r"(^|[\s{,])model\s*:").expect("pattern");
    let label = Regex::new(r#"(^|[\s{,])label\s*:\s*["'`]\["#).expect("pattern");
    call.captures_iter(script)
        .filter_map(|captures| {
            let args = captures.get(1)?;
            let line = script[..args.start()].split('\n').count();
            let problem = match (model.is_match(args.as_str()), label.is_match(args.as_str())) {
                (true, true) => return None,
                (false, true) => "agent() needs model",
                (true, false) => "agent() needs label starting with a bracketed model tag, e.g. label: '[Sonnet 5.5] ...'",
                (false, false) => "agent() needs model and label starting with a bracketed model tag, e.g. label: '[Sonnet 5.5] ...'",
            };
            Some((line, problem))
        })
        .collect()
}

pub fn workflow_gate(payload: &Value, _side: &Side) -> Outcome {
    let Some(script) = payload["tool_input"].get("script").and_then(Value::as_str) else {
        return advise("workflow-gate: workflow run by name, script not linted (KIT-T461) - every agent() in it must still pass model and a [Model] label.\n");
    };
    let problems = unlabelled(script);
    if problems.is_empty() {
        return Outcome::default();
    }
    let mut lines = vec!["BLOCKED: Workflow script has unlabelled agent() calls (KIT-T461). Every row the maintainer sees must show its model.".to_string()];
    lines.extend(problems.iter().map(|(line, problem)| format!("  line {line}: {problem}")));
    lines.push("Pass model: 'sonnet'|'opus'|'haiku'|'fable' (the capability table's family for the job) and label: '[Sonnet 5.5] what it does' on each call.".to_string());
    lines.push("Deliberate exception: put [allow-unlabelled-workflow: <reason>] in the script.".to_string());
    Outcome { status: 2, stderr: format!("{}\n\n{}\n", lines.join("\n"), triage::TRIAGE_LINE), ..Outcome::default() }
}
