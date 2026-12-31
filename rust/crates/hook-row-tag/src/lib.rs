//! PreToolUse (Bash|PowerShell|Monitor): puts the owning agent's model on every task row the call creates, and the build
//! prefix on a background cargo command (hooks/row-tag.mjs, KIT-T461). Changes the input only.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_broker::build_wrap::shimmed_command;
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::questions::agent_format::MODEL_UNKNOWN;
use kit_store::tickets::model_tag::{is_known_model, latest_assistant_model, model_display, strip_model_tag, Definitions, Ladder};
use kit_store::tool_writes::writer_id;
use serde_json::Value;

pub const CHECK: &dyn Check = &RowTag;

const LABEL_MAX: usize = 60;

pub struct RowTag;

fn text_of<'a>(call: &'a Call, key: &str) -> &'a str {
    jstext::trim(call.payload.input_text(key))
}

/// A foreground shell is one tool call in a transcript; only a background shell or a monitor is a row.
fn makes_row(call: &Call) -> bool {
    let background = call.payload.tool_input().get("run_in_background");
    call.payload.tool_name() == "Monitor" || background.is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"))
}

fn clip(text: &str) -> String {
    let one = text.split(jstext::is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let units: Vec<u16> = one.encode_utf16().collect();
    if units.len() > LABEL_MAX { format!("{}…", String::from_utf16_lossy(&units[..LABEL_MAX - 1])) } else { one }
}

/// The model in the sidechain's `.meta.json`, for an owner with no assistant turn yet.
fn sidechain_model(transcript: &str) -> String {
    let name = jspath::basename(Style::native(), transcript);
    let lower = name.to_ascii_lowercase();
    if !(lower.starts_with("agent-") && lower.ends_with(".jsonl") && lower.len() > "agent-.jsonl".len()) {
        return String::new();
    }
    let meta = jspath::join(Style::native(), &[&jspath::dirname(Style::native(), transcript), &format!("{}.meta.json", &name[..name.len() - ".jsonl".len()])]);
    let read = std::fs::read(meta).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    read.and_then(|v| v["model"].as_str().map(str::to_string)).unwrap_or_default()
}

fn owner_tag(call: &Call) -> String {
    let transcript = call.payload.text("transcript_path");
    let mut model = latest_assistant_model(transcript);
    if model.is_empty() {
        model = sidechain_model(transcript);
    }
    model
}

/// `description` with the label of the model shown as `display`, "" for an unknown one. An answer may be asked for with the
/// model known and judged again with it unknown, or the other way round, so what either gives comes out of both unchanged:
/// the unknown model rewrites no label, and its own label stands once it is there.
fn labelled(description: &str, display: &str, ladder: Option<&Ladder>) -> String {
    let inner = description.strip_prefix('[').and_then(|rest| rest.split_once(']')).map(|(inner, _)| inner);
    let names_a_model = inner.is_some_and(|inner| is_known_model(inner, ladder));
    if description.starts_with(MODEL_UNKNOWN) || (display.is_empty() && names_a_model) {
        return description.to_string();
    }
    if display.is_empty() {
        return format!("{MODEL_UNKNOWN} {description}");
    }
    let tag = format!("[{display}]");
    // The tag it would add is taken off first: a call sent again with the label must come out the same.
    let bare = description.strip_prefix(tag.as_str()).map_or(description, jstext::trim);
    format!("{tag} {}", strip_model_tag(bare, ladder))
}

impl Check for RowTag {
    fn name(&self) -> &'static str {
        "row-tag"
    }

    fn check_id(&self) -> &'static str {
        "row-label"
    }

    fn run(&self, call: &Call) -> Verdict {
        let tool = call.payload.tool_name();
        if !matches!(tool, "Bash" | "PowerShell" | "Monitor") || !makes_row(call) {
            return Ok(Answer::pass());
        }
        let mut description = text_of(call, "description").to_string();
        if description.is_empty() {
            description = clip(jstext::trim(call.payload.written_command()));
        }
        if description.is_empty() {
            return Ok(Answer::pass());
        }
        let ladder = read_ladder(&Definitions { env: &call.env, kit_root: &call.kit_root }).ok();
        let display = model_display(&owner_tag(call), ladder.as_ref());
        let label = labelled(&description, &display, ladder.as_ref());
        let wrapped = (tool != "Monitor")
            .then(|| {
                let writer = writer_id(call.payload.session_id(), &call.agent());
                shimmed_command(call.payload.command(), tool, &hook_build_wrap::shim_dir(&call.kit_root), &writer, call.payload.cwd(), &call.env)
            })
            .flatten();
        let mut input = call.payload.written_input().clone();
        if wrapped.is_none() && input.get("description").and_then(Value::as_str) == Some(label.as_str()) {
            return Ok(Answer::pass());
        }
        input.insert("description".to_string(), Value::from(label));
        if let Some(wrapped) = wrapped {
            input.insert("command".to_string(), Value::from(call.payload.as_written(&wrapped)));
        }
        Ok(Answer::pass().change_input(input))
    }
}
