//! Stand-ins that drive the comparison end to end until the hooks' own ports exist. Each covers only the paths its
//! cases take and is no port: `workflow-gate` (no comment masking, escape or script file), `workspace-crate-guard` (no
//! glob or exclusion reading), `big-ask-nudge` and `context7-ledger`.

use std::fs;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::{jstext, paths};
use regex::Regex;
use serde_json::{json, Value};

mod triage;

use triage::TRIAGE_LINE;

const BIG_ASK_UNITS: usize = 150;
const SCOPE_SIGNALS: &str = r"(?i)\b(redesign|architecture|migrate|new system|from scratch|overhaul|rework the|end-?to-?end|across the (?:whole|entire)|throughout the (?:whole|entire|codebase|system|app)|every service|system-?wide)\b";

pub struct BigAskNudge;

impl Check for BigAskNudge {
    fn name(&self) -> &'static str {
        "big-ask-nudge"
    }

    fn check_id(&self) -> &'static str {
        "big-ask"
    }

    fn run(&self, call: &Call) -> Verdict {
        let prompt = call.payload.prompt();
        let big = prompt.encode_utf16().count() >= BIG_ASK_UNITS && Regex::new(SCOPE_SIGNALS)?.is_match(prompt);
        if !big || !paths::adopted(&paths::git_root(call.work_dir(), &call.env)) {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().note("big ask detected — engage plan → research (docs/research/) → task-loop before implementing (see /drain, /work); don't one-shot it.\n"))
    }
}

pub struct Context7Ledger;

impl Check for Context7Ledger {
    fn name(&self) -> &'static str {
        "context7-ledger"
    }

    fn check_id(&self) -> &'static str {
        "ledger"
    }

    fn run(&self, call: &Call) -> Verdict {
        let tool = call.payload.tool_name();
        if !Regex::new(r"(?i)^mcp__.*context7")?.is_match(tool) {
            return Ok(Answer::pass());
        }
        let pick = |keys: &[&str]| {
            keys.iter().map(|k| jstext::trim(call.payload.input_text(k))).find(|v| !v.is_empty()).unwrap_or("").to_string()
        };
        let library = pick(&["libraryName", "libraryId", "library", "context7CompatibleLibraryID"]);
        let parts = [library, pick(&["query", "topic", "prompt"])];
        let query = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" | ");
        let file = call.env.get("CLAUDE_KIT_CONTEXT7_LEDGER").ok_or("no ledger in the fixture")?;
        let row = format!("{}\n", jstext::to_json(&json!({ "ts": call.iso_now(), "tool": tool, "query": query })));
        fs::write(file, fs::read_to_string(file).unwrap_or_default() + &row)?;
        let plugin = call.env.get("CLAUDE_PLUGIN_ROOT").ok_or("no plugin root in the fixture")?;
        let index = jspath::join(Style::native(), &[plugin, "research", "README.md"]);
        let lower = query.to_lowercase();
        let doc = Regex::new(r"\[[^\]]*\]\(([^)]+\.md)\)")?;
        let hit = fs::read_to_string(index).unwrap_or_default().lines().find_map(|line| {
            let cell = line.trim().strip_prefix('|')?.split('|').next()?.to_string();
            let file = doc.captures(&cell)?.get(1)?.as_str().to_string();
            let stem = file.trim_end_matches(".md").to_lowercase();
            let stem = stem.strip_prefix("lib-").unwrap_or(&stem).to_string();
            stem.split(['-', '_', '.']).any(|t| t.len() >= 3 && lower.contains(t)).then_some(file)
        });
        Ok(match hit {
            Some(file) => Answer::pass().note(&format!("[context7-ledger] KB already covers this: research/{file} — read it before the next metered call (KIT-D055: kit KB first, context7 last). Distil this answer back into that doc.\n")),
            None => Answer::pass(),
        })
    }
}

/// The calls a script without comments or strings in its arguments leaves unlabelled.
fn unlabelled(script: &str) -> Result<Vec<(usize, &'static str)>, regex::Error> {
    let call = Regex::new(r"(?:^|[^\w.$])agent\s*\(([^()]*)\)")?;
    let model = Regex::new(r"(^|[\s{,])model\s*:")?;
    let label = Regex::new(r#"(^|[\s{,])label\s*:\s*["'`]\["#)?;
    let found = call.captures_iter(script).filter_map(|captures| {
        let args = captures.get(1)?;
        let line = script[..args.start()].split('\n').count();
        let problem = match (model.is_match(args.as_str()), label.is_match(args.as_str())) {
            (true, true) => return None,
            (false, true) => "agent() needs model",
            (true, false) => "agent() needs label starting with a bracketed model tag, e.g. label: '[Sonnet 5.5] ...'",
            (false, false) => "agent() needs model and label starting with a bracketed model tag, e.g. label: '[Sonnet 5.5] ...'",
        };
        Some((line, problem))
    });
    Ok(found.collect())
}

pub struct WorkflowGate;

impl Check for WorkflowGate {
    fn name(&self) -> &'static str {
        "workflow-gate"
    }

    fn check_id(&self) -> &'static str {
        "workflow-labels"
    }

    fn run(&self, call: &Call) -> Verdict {
        let problems = unlabelled(call.payload.input_text("script"))?;
        if problems.is_empty() {
            return Ok(Answer::pass());
        }
        let mut lines = vec!["BLOCKED: Workflow script has unlabelled agent() calls (KIT-T461). Every row the maintainer sees must show its model.".to_string()];
        lines.extend(problems.iter().map(|(line, problem)| format!("  line {line}: {problem}")));
        lines.push("Pass model: 'sonnet'|'opus'|'haiku'|'fable' (the capability table's family for the job) and label: '[Sonnet 5.5] what it does' on each call.".to_string());
        lines.push("Deliberate exception: put [allow-unlabelled-workflow: <reason>] in the script.".to_string());
        Ok(Answer::refuse(format!("{}\n\n{TRIAGE_LINE}\n", lines.join("\n"))))
    }
}

/// `excludeFooter(id)` of `hooks/lib/exclusions.mjs`.
fn footer(id: &str) -> String {
    [
        String::new(),
        format!("To exclude from this check (id: {id}) — add ONE:"),
        "  • path glob in .claude-kit-ignore.yaml:".to_string(),
        format!("      {id}:"),
        "        - path/to/dir/**".to_string(),
        "  • in-source marker (// or # or --):".to_string(),
        format!("      // claude-kit-ignore-start {id}"),
        "      ...excluded lines...".to_string(),
        "      // claude-kit-ignore-end".to_string(),
        format!("    (or // claude-kit-ignore-file {id} | // claude-kit-ignore-line {id} | trailing // claude-kit-ignore {id})"),
        String::new(),
        TRIAGE_LINE.to_string(),
        String::new(),
    ]
    .join("\n")
}

pub struct CrateGuard;

impl Check for CrateGuard {
    fn name(&self) -> &'static str {
        "workspace-crate-guard"
    }

    fn check_id(&self) -> &'static str {
        "crate-target"
    }

    fn run(&self, call: &Call) -> Verdict {
        let style = Style::native();
        let file = call.payload.file_path();
        let crate_dir = jspath::dirname(style, &jspath::normalize(style, file));
        let workspace_dir = jspath::dirname(style, &jspath::dirname(style, &crate_dir));
        let workspace = jspath::join(style, &[&workspace_dir, "Cargo.toml"]);
        let member = fs::read_to_string(&workspace).is_ok_and(|text| text.contains("\"crates/*\""));
        let built = ["src/lib.rs", "src/main.rs"].iter().any(|t| fs::metadata(jspath::join(style, &[&crate_dir, t])).is_ok());
        if !member || built {
            return Ok(Answer::pass());
        }
        let text = [
            format!("WORKSPACE CRATE GUARD (advisory): {crate_dir} is a member of the Cargo workspace {workspace} (members = \"crates/*\") but has no src/lib.rs, src/main.rs or declared [lib]/[[bin]] target."),
            "Every cargo command in the workspace fails to load until the target exists, for every writer sharing the tree: write the crate's src/lib.rs (or src/main.rs) stub now.".to_string(),
            footer(self.check_id()),
        ]
        .join("\n");
        Ok(Answer::pass().context(text))
    }
}

/// The text a payload's `prompt` needs to count as a big ask.
pub fn big_prompt(value: &str) -> Value {
    Value::from(format!("{value} {}", "detail ".repeat(30)))
}
