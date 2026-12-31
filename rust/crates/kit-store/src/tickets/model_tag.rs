//! The model of a delegation (hooks/model-tag.mjs): which one a dispatch runs on and the one label form it is shown in.
//! `ladder` is the capability table, `None` when it cannot be read.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, local_files, paths, Env};
use regex::Regex;
use serde_json::Value;

use super::js_text::JS_SPACE;
use super::tool_list::listed_tools;
use crate::frameworks::turn_writes::superproject;

pub use super::dispatch_ladder::Ladder;

const TRANSCRIPT_TAIL_BYTES: u64 = 256 * 1024;
/// How far back a turn is looked for, each look this many times longer than the one before.
const TRANSCRIPT_REACH_BYTES: u64 = 16 * 1024 * 1024;
const REACH_GROWTH: u64 = 4;
const DEFINITION_HEAD_UNITS: usize = 4 * 1024;
const TAG_LABEL_MAX: usize = 40;
const HARNESS_FAMILIES: &[&str] = &["opus", "sonnet", "haiku", "fable"];

static FAMILY_ID: LazyLock<Option<fancy_regex::Regex>> =
    LazyLock::new(|| fancy_regex::Regex::new(r"(?i)claude-([a-z]+)-([0-9]+)(?:-([0-9]{1,2})(?![0-9]))?").ok());
static VENDOR_ID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:claude|gpt|gemini|llama|mistral|us\.anthropic|anthropic)[A-Za-z0-9_.\-\[\]:]*$").ok()
});
static CONTEXT_SUFFIX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]$").ok());
static LEADING_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&format!(r"^\[([^\]]+)\]{JS_SPACE}*")).ok());
static ALLOW_FABLE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)\[allow-fable(?-u:\b)").ok());
static FRONTMATTER: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^---\r?\n([\s\S]*?)\r?\n---").ok());
static MODEL_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let space_or_hash = JS_SPACE.replacen('[', "[^#", 1);
    Regex::new(&format!(r"(?m)^model:{JS_SPACE}*({space_or_hash}+)")).ok()
});
static JOB_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&format!(r"(?m)^job:{JS_SPACE}*([A-Za-z0-9_-]+)")).ok());

fn id_display(id: &str) -> Option<String> {
    let found = FAMILY_ID.as_ref()?.captures(id).ok()??;
    let family = found.get(1)?.as_str().to_ascii_lowercase();
    let (head, tail) = family.split_at(1);
    let minor = found.get(3).map_or_else(String::new, |m| format!(".{}", m.as_str()));
    Some(format!("{}{tail} {}{minor}", head.to_ascii_uppercase(), found.get(2)?.as_str()))
}

fn alias<'a>(ladder: Option<&'a Ladder>, name: &str) -> Option<&'a str> {
    ladder?.aliases.get(name)?.as_str().filter(|id| !id.is_empty())
}

/// Every family the table names, as alias or in a job row.
fn known_families(ladder: Option<&Ladder>) -> Vec<String> {
    let Some(ladder) = ladder else { return Vec::new() };
    let mut families: Vec<String> = ladder.aliases.keys().cloned().collect();
    for row in ladder.jobs.values() {
        for key in ["family", "alternate", "fallback"] {
            if let Some(family) = row.get(key).and_then(Value::as_str).filter(|f| !f.is_empty()) {
                families.push(family.to_lowercase());
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    families.retain(|f| seen.insert(f.clone()));
    families
}

/// An id or alias as `Family N[.M]`; anything else verbatim; "" for no value.
pub fn model_display(raw: &str, ladder: Option<&Ladder>) -> String {
    let value = jstext::trim(raw);
    if value.is_empty() {
        return String::new();
    }
    if let Some(display) = id_display(value) {
        return display;
    }
    let bare = CONTEXT_SUFFIX.as_ref().map_or_else(|| value.into(), |p| p.replace(value, ""));
    match alias(ladder, &bare.to_lowercase()) {
        Some(id) => id_display(id).unwrap_or_else(|| id.to_string()),
        None => value.to_string(),
    }
}

/// True when `raw` names a model the kit can label.
pub fn is_known_model(raw: &str, ladder: Option<&Ladder>) -> bool {
    let value = jstext::trim(raw);
    if value.is_empty() {
        return false;
    }
    if VENDOR_ID.as_ref().is_some_and(|p| p.is_match(value)) {
        return true;
    }
    let mut families: Vec<String> = HARNESS_FAMILIES.iter().map(|f| f.to_string()).collect();
    families.extend(known_families(ladder));
    let pattern = format!(r"(?i)^(?:{})(?:(?:{JS_SPACE}|[.\-])?[0-9]+(?:[.\-][0-9]+)?)?(?:\[[^\]]*\])?$", families.join("|"));
    Regex::new(&pattern).is_ok_and(|p| p.is_match(value))
}

fn leading_tag<'a>(text: &'a str, ladder: Option<&Ladder>) -> Option<&'a str> {
    let found = LEADING_TAG.as_ref()?.captures(text)?;
    let inner = found.get(1)?.as_str();
    if inner.encode_utf16().count() > TAG_LABEL_MAX {
        return None;
    }
    let label = jstext::trim(inner);
    let whole = found.get(0)?.as_str();
    if VENDOR_ID.as_ref().is_some_and(|p| p.is_match(label)) {
        return Some(whole);
    }
    let families = known_families(ladder);
    if families.is_empty() {
        return None;
    }
    let pattern = format!(r"(?i)^(?:{})(?:(?:{JS_SPACE}|[.\-])?[0-9]+(?:[.\-][0-9]+)?)?$", families.join("|"));
    Regex::new(&pattern).is_ok_and(|p| p.is_match(label)).then_some(whole)
}

/// The description without a leading model tag.
pub fn strip_model_tag<'a>(description: &'a str, ladder: Option<&Ladder>) -> &'a str {
    match leading_tag(description, ladder) {
        Some(tag) => description[tag.len()..].trim_start_matches(jstext::is_space),
        None => description,
    }
}

/// `[<display>] <description>`, replacing any leading model tag.
pub fn tag_description(description: &str, display: &str, ladder: Option<&Ladder>) -> String {
    if display.is_empty() {
        return description.to_string();
    }
    format!("[{display}] {}", strip_model_tag(description, ladder))
}

/// What agent definitions are searched with: `kit_root` is the plugin whose code is running.
#[derive(Clone, Copy, Debug)]
pub struct Definitions<'a> {
    pub env: &'a Env,
    pub kit_root: &'a str,
}

impl Definitions<'_> {
    /// The projects above the repo of `root`, the nearest first. They are the same for every type an event asks about.
    fn superprojects(&self, root: &str) -> Vec<String> {
        self.env.once("superprojects", root, |env| {
            let mut chain: Vec<String> = Vec::new();
            let mut top = paths::git_root(root, env);
            while !top.is_empty() {
                let up = superproject(&top, env);
                if up.is_empty() || chain.contains(&up) {
                    break;
                }
                chain.push(up.clone());
                top = up;
            }
            chain
        })
    }

    /// The frontmatter of the first definition of `subagent_type`: plugin, project chain, then user. A roster holds
    /// a row per agent and few types, so each is read once an event.
    fn frontmatter(&self, root: &str, subagent_type: &str) -> String {
        let key = format!("{root}\0{}\0{subagent_type}", self.kit_root);
        self.env.once("agent-definition", &key, |_| self.read_frontmatter(root, subagent_type))
    }

    fn read_frontmatter(&self, root: &str, subagent_type: &str) -> String {
        let name = jstext::trim(subagent_type.rsplit(':').next().unwrap_or(""));
        if name.is_empty() {
            return String::new();
        }
        let style = Style::native();
        let file = format!("{name}.md");
        let mut probes = Vec::new();
        if let Some(plugin) = self.env.non_empty("CLAUDE_PLUGIN_ROOT") {
            probes.push(jspath::join(style, &[plugin, "agents", &file]));
        }
        probes.push(jspath::join(style, &[self.kit_root, "agents", &file]));
        if !root.is_empty() {
            for project in std::iter::once(root.to_string()).chain(self.superprojects(root)) {
                probes.push(jspath::join(style, &[&project, ".claude", "agents", &file]));
            }
        }
        probes.push(jspath::join(style, &[&self.env.home_dir(), ".claude", "agents", &file]));
        for probe in probes {
            let Ok(bytes) = fs::read(&probe) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let mut units = 0;
            let head: String = text
                .chars()
                .take_while(|c| {
                    units += c.len_utf16();
                    units <= DEFINITION_HEAD_UNITS
                })
                .collect();
            return FRONTMATTER.as_ref().and_then(|p| p.captures(&head)).map_or_else(String::new, |c| c[1].to_string());
        }
        String::new()
    }

    fn line(&self, pattern: &Option<Regex>, root: &str, subagent_type: &str) -> Option<String> {
        let fm = self.frontmatter(root, subagent_type);
        pattern.as_ref()?.captures(&fm).map(|c| c[1].to_string())
    }

    /// The `model:` pin of the definition, "" when none or `inherit`.
    pub fn pinned_model(&self, root: &str, subagent_type: &str) -> String {
        self.line(&MODEL_LINE, root, subagent_type).filter(|m| m != "inherit").unwrap_or_default()
    }

    /// The default `job:` of the definition, "" when none.
    pub fn definition_job(&self, root: &str, subagent_type: &str) -> String {
        self.line(&JOB_LINE, root, subagent_type).map(|job| job.to_lowercase()).unwrap_or_default()
    }

    /// The `tools:` list; `None` when unknown or everything, so the type may write.
    pub fn definition_tools(&self, root: &str, subagent_type: &str) -> Option<Vec<String>> {
        listed_tools(&self.frontmatter(root, subagent_type))
    }

    /// The call's `model`, else the definition's pin, else the session's latest model; "" when indeterminate.
    pub fn resolve_dispatch_model(&self, root: &str, input: &Value, payload: &Value) -> String {
        let explicit = input.get("model").and_then(Value::as_str).map_or("", jstext::trim);
        if !explicit.is_empty() {
            return explicit.to_string();
        }
        let text = |key: &str| input.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let pinned = self.pinned_model(root, text("subagent_type").or_else(|| text("agent_type")).unwrap_or(""));
        if !pinned.is_empty() {
            return pinned;
        }
        latest_assistant_model(payload.get("transcript_path").and_then(Value::as_str).unwrap_or(""))
    }

    /// The model a dispatch row carries: the resolved one, or `fable` for a deliberate inherit.
    pub fn row_model(&self, root: &str, input: &Value, payload: &Value) -> String {
        let resolved = self.resolve_dispatch_model(root, input, payload);
        if !resolved.is_empty() {
            return resolved;
        }
        let text = |key: &str| input.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let prompt = text("prompt").or_else(|| text("message")).unwrap_or("");
        let allowed = self.env.get("CLAUDE_KIT_ALLOW_FABLE").unwrap_or("").to_ascii_lowercase();
        let escaped = ALLOW_FABLE.as_ref().is_some_and(|p| p.is_match(prompt)) || ["1", "true", "yes"].contains(&allowed.as_str());
        if escaped { "fable".to_string() } else { String::new() }
    }
}

/// The model of the last assistant row in `rows`, which may open in the middle of one.
fn last_model(rows: &str) -> Option<String> {
    let turns = rows.split('\n').rev().filter(|line| line.contains("\"assistant\"")).filter_map(|line| serde_json::from_str::<Value>(jstext::trim(line)).ok());
    turns.filter(|row| row.get("type").and_then(Value::as_str) == Some("assistant")).find_map(|row| {
        let model = row.get("message")?.get("model")?.as_str()?;
        (!model.is_empty() && !model.starts_with('<')).then(|| model.to_string())
    })
}

/// The model of the latest assistant turn of a transcript, "" when indeterminate. The harness writes a turn only once its
/// first call is answered, so the last one written can stand behind a tool result of megabytes: the look goes further
/// back until it finds one.
pub fn latest_assistant_model(transcript: &str) -> String {
    let look = || -> std::io::Result<Option<String>> {
        let mut file = local_files::open(transcript)?;
        let size = file.metadata()?.len();
        let mut reach = TRANSCRIPT_TAIL_BYTES;
        loop {
            file.seek(SeekFrom::Start(size.saturating_sub(reach)))?;
            let mut bytes = Vec::new();
            file.by_ref().take(reach).read_to_end(&mut bytes)?;
            let found = last_model(&String::from_utf8_lossy(&bytes));
            if found.is_some() || reach >= size.min(TRANSCRIPT_REACH_BYTES) {
                return Ok(found);
            }
            reach *= REACH_GROWTH;
        }
    };
    if transcript.is_empty() {
        return String::new();
    }
    look().ok().flatten().unwrap_or_default()
}
