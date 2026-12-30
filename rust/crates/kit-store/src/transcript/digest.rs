//! What one transcript line leaves behind. A digest built whole keeps every entry; one the reader keeps drops what
//! came before the newest prompt of the maintainer, which no walker reads past.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::iso_time::date_parse;
use kit_base::kit_command::as_named;
use kit_base::{jsjson, jstext};
use regex::bytes::Regex as BytesRegex;
use regex::Regex;
use serde_json::{Map, Value};

use crate::block_triage::FULL_RULE_MARK;
use crate::dispatch::harness_frames::from_elsewhere;
use crate::dispatch::turn_text::{harness_text, is_system_notice};
use crate::frameworks::assistant_text::{assistant_blocks_of, assistant_text_of, Block};
use crate::questions::summary_drafts::SUMMARY_PREFIX;
use crate::transcript::refusal::is_refusal;

/// The most text the entries of one kept transcript hold; the oldest after the prompt go first.
const WINDOW_BYTES: usize = 8 * 1024 * 1024;
const QUESTION_TOOLS: [&str; 2] = ["AskUserQuestion", "request_user_input"];
const SKILL_TOOL: &str = "Skill";
const SHOWN_TYPE: &str = "hook_system_message";

static TICKET_ID: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r"(?-u:\b)[A-Z][A-Z0-9]*-T[0-9]+(?-u:\b)").expect("fixed pattern"));
static ID_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z][A-Z0-9]*-T[0-9]+").expect("fixed pattern"));
static KEYED_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)([A-Z][A-Z0-9]+)-T[0-9]{1,4}(?-u:\b)").expect("fixed pattern"));
static BARE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^-0-9A-Za-z_])T([0-9]{1,4})(?-u:\b)").expect("fixed pattern"));
static SHA_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?-u:\b)[0-9a-f]{7,40}(?-u:\b)").expect("fixed pattern"));

/// A user-role entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserEntry {
    /// The string content, else its text blocks joined by newlines.
    pub text: String,
    /// The entry names its own type, `user`: a tool call walk trusts no role taken from the message.
    pub typed: bool,
    pub tool_result: bool,
    pub meta: bool,
    pub compact_summary: bool,
    /// Written by a peer, a task or a hook.
    pub elsewhere: bool,
    /// The timestamp, when it reads as a time.
    pub at_ms: Option<i64>,
    /// The calls a hook refused, as `JSON.stringify` writes their ids.
    pub denied: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Prose(Block),
    /// A kept digest holds only what a hook reads of the input: a question tool's whole input, else its command,
    /// prompt and skill.
    Call { id: Value, name: String, input: Value },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    User(UserEntry),
    /// `typed` as on [`UserEntry`].
    Assistant { typed: bool, items: Vec<Item> },
    /// A Stop hook run: no Stop gate has read what came before it anew.
    StopSummary,
    /// A questionnaire summary the PreToolUse gate showed for a call.
    Shown { call_id: String, summary: String },
}

#[derive(Clone, Debug, Default)]
pub struct Digest {
    /// Oldest first.
    pub entries: Vec<Entry>,
    /// Every ticket id standing as a word in any line.
    pub named_ids: HashSet<String>,
    /// Ids an Agent or Task call's input held, the bare ones spelled out.
    pub dispatched_ids: HashSet<String>,
    /// Ids a SendMessage held, each with its newest time; `None` when one had no time.
    pub handoff_ids: HashMap<String, Option<i64>>,
    /// The skill of the newest Skill call, empty when none.
    pub skill: String,
    /// The newest assistant text among the entries dropped.
    pub earlier_reply: Option<String>,
    /// The maintainer's newest message, mid-turn ones included, and whether a turn has ended since it.
    pub latest: Option<(String, bool)>,
    /// A user entry held the full block-triage rule.
    pub triage_rule_shown: bool,
    /// Each token once, in the order first said.
    shas_before_last: Vec<String>,
    shas_kept: HashSet<String>,
    last_entry_shas: Vec<String>,
    bytes: usize,
}

fn content(entry: &Value) -> Option<&Value> {
    entry.get("message").and_then(|m| m.get("content"))
}

fn is_type(value: &Value, wanted: &str) -> bool {
    value.get("type").and_then(Value::as_str) == Some(wanted)
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| is_type(b, "text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn user_entry(entry: &Value, typed: bool) -> UserEntry {
    let content = content(entry);
    let blocks = content.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let flag = |key: &str| entry.get(key) == Some(&Value::Bool(true));
    let denied = blocks
        .iter()
        .filter(|b| typed && is_type(b, "tool_result") && is_refusal(entry, b))
        .filter_map(|b| b.get("tool_use_id").map(jstext::to_json))
        .collect();
    UserEntry {
        text: text_of(content),
        typed,
        tool_result: blocks.iter().any(|b| is_type(b, "tool_result")),
        meta: flag("isMeta"),
        compact_summary: flag("isCompactSummary"),
        elsewhere: from_elsewhere(entry),
        // The harness writes its times with a zone.
        at_ms: entry.get("timestamp").and_then(Value::as_str).and_then(|at| date_parse(at, 0)),
        denied,
    }
}

/// True for an entry every walker stops at: no hook reads what came before it.
fn is_prompt(user: &UserEntry) -> bool {
    let text = jstext::trim(&user.text);
    !(user.tool_result || user.meta || user.compact_summary || user.elsewhere || text.is_empty() || user.at_ms.is_none())
        && !harness_text(text)
        && !is_system_notice(text)
}

/// The command names the kit's commands as a check reads them.
fn kept_input(name: &str, input: &Value) -> Value {
    if QUESTION_TOOLS.contains(&name) {
        return input.clone();
    }
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let command = text("command").map(|command| ("command", as_named(command).into_owned()));
    let others = ["prompt", "skill"].into_iter().filter_map(|key| Some((key, text(key)?.to_string())));
    let kept: Map<String, Value> =
        command.into_iter().chain(others).map(|(key, text)| (key.to_string(), Value::from(text))).collect();
    Value::Object(kept)
}

/// The ticket ids a dispatch input names: each id in its JSON, and each bare `T###` under every key the JSON names.
fn ids_of_input(input: &Value) -> Vec<String> {
    let text = match input {
        Value::Null => "{}".to_string(),
        other => jstext::to_json(other),
    };
    let mut ids: Vec<String> = ID_TOKEN.find_iter(&text).map(|m| m.as_str().to_string()).collect();
    let keys: HashSet<&str> = KEYED_ID.captures_iter(&text).filter_map(|c| c.get(1).map(|m| m.as_str())).collect();
    if keys.is_empty() {
        return ids;
    }
    // A match takes the character before the `T`, so the search resumes at the digits, not after the match.
    let mut at = 0;
    while let Some(found) = BARE_ID.captures_at(&text, at) {
        let number = found.get(1).expect("the pattern has one group");
        ids.extend(keys.iter().map(|key| format!("{key}-T{}", number.as_str())));
        at = number.end();
    }
    ids
}

fn entry_size(entry: &Entry) -> usize {
    match entry {
        Entry::User(user) => user.text.len(),
        Entry::Assistant { items, .. } => items
            .iter()
            .map(|item| match item {
                Item::Prose(block) => block.text.len(),
                Item::Call { input, .. } => input.as_object().map_or(0, |o| o.values().map(|v| v.as_str().map_or(256, str::len)).sum()),
            })
            .sum(),
        Entry::StopSummary => 0,
        Entry::Shown { summary, .. } => summary.len(),
    }
}

impl Digest {
    /// Every entry of the file's text, none dropped.
    pub fn whole(text: &str) -> Digest {
        let mut digest = Digest::default();
        for line in text.split('\n') {
            digest.push_line(line.as_bytes(), false);
        }
        digest
    }

    /// Adds one line. With `trim`, a prompt of the maintainer drops everything before it. A line that is no JSON leaves
    /// only the ids named in it.
    pub(super) fn push_line(&mut self, line: &[u8], trim: bool) {
        if line.is_empty() {
            return;
        }
        for found in TICKET_ID.find_iter(line) {
            let id = std::str::from_utf8(found.as_bytes()).expect("the pattern is ASCII");
            if !self.named_ids.contains(id) {
                self.named_ids.insert(id.to_string());
            }
        }
        let text = String::from_utf8_lossy(line);
        let Ok(value) = jsjson::parse(&text) else {
            return;
        };
        self.triage_rule_shown = self.triage_rule_shown || (is_type(&value, "user") && text.contains(FULL_RULE_MARK));
        self.session_facts(&value);
        self.typed_message(&value);
        let Some(entry) = entry_of(&value, trim) else {
            return;
        };
        if trim && matches!(&entry, Entry::User(user) if is_prompt(user)) {
            if let Some(reply) = self.newest_reply() {
                self.earlier_reply = Some(reply);
            }
            self.entries.clear();
            self.bytes = 0;
        }
        self.bytes += entry_size(&entry);
        self.entries.push(entry);
        // The first entry is the prompt the turn is bounded by.
        while trim && self.bytes > WINDOW_BYTES && self.entries.len() > 2 {
            self.bytes -= entry_size(&self.entries.remove(1));
        }
    }

    /// A message sent while a turn runs is a `queued_command` attachment, not a user entry.
    fn typed_message(&mut self, value: &Value) {
        if is_type(value, "system") && value.get("subtype").and_then(Value::as_str) == Some("turn_duration") {
            if let Some(latest) = &mut self.latest {
                latest.1 = true;
            }
            return;
        }
        let queued = value.get("attachment").filter(|a| is_type(value, "attachment") && is_type(a, "queued_command"));
        let text = match queued {
            Some(attachment) => attachment.get("prompt").and_then(Value::as_str).unwrap_or("").to_string(),
            None => {
                let role = value.get("type").and_then(Value::as_str).filter(|s| !s.is_empty());
                let role = role.or_else(|| value.get("message").and_then(|m| m.get("role")).and_then(Value::as_str));
                let flagged = |key: &str| value.get(key) == Some(&Value::Bool(true));
                let result = content(value).and_then(Value::as_array).is_some_and(|b| b.iter().any(|b| is_type(b, "tool_result")));
                if role != Some("user") || flagged("isMeta") || flagged("isCompactSummary") || result {
                    return;
                }
                match content(value) {
                    Some(Value::Array(blocks)) => blocks
                        .iter()
                        .filter(|b| is_type(b, "text"))
                        .map(|b| b.get("text").and_then(Value::as_str).unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    other => text_of(other),
                }
            }
        };
        let text = jstext::trim(&text);
        if !text.is_empty() && !harness_text(text) {
            self.latest = Some((text.to_string(), false));
        }
    }

    fn session_facts(&mut self, value: &Value) {
        let role = value.get("type").and_then(Value::as_str).filter(|s| !s.is_empty());
        let role = role.or_else(|| value.get("message").and_then(|m| m.get("role")).and_then(Value::as_str));
        if role == Some("assistant") {
            for sha in self.last_entry_shas.drain(..) {
                if self.shas_kept.insert(sha.clone()) {
                    self.shas_before_last.push(sha);
                }
            }
            let said = assistant_text_of(content(value).unwrap_or(&Value::Null));
            self.last_entry_shas = SHA_TOKEN.find_iter(&said).map(|m| m.as_str().to_lowercase()).collect();
        }
        let Some(blocks) = content(value).and_then(Value::as_array) else {
            return;
        };
        let at = value.get("timestamp").and_then(Value::as_str).and_then(|at| date_parse(at, 0));
        for block in blocks.iter().filter(|b| is_type(b, "tool_use")) {
            let input = block.get("input").unwrap_or(&Value::Null);
            match block.get("name").and_then(Value::as_str).unwrap_or("") {
                "Agent" | "Task" => self.dispatched_ids.extend(ids_of_input(input)),
                "SendMessage" => {
                    for id in ids_of_input(input) {
                        let newest = self.handoff_ids.entry(id).or_insert(at);
                        *newest = newest.zip(at).map(|(a, b)| a.max(b));
                    }
                }
                SKILL_TOOL if role == Some("assistant") => {
                    if let Some(skill) = input.get("skill").and_then(Value::as_str) {
                        self.skill = skill.to_string();
                    }
                }
                _ => {}
            }
        }
    }

    /// The newest non-empty assistant text of the kept entries.
    fn newest_reply(&self) -> Option<String> {
        self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Assistant { items, .. } => Some(said(items)).filter(|text| !text.is_empty()),
            _ => None,
        })
    }

    /// The 7 to 40 digit hex tokens assistant entries said, the newest entry's left out: it is the reply being judged.
    pub fn shas_named_before(&self) -> &[String] {
        &self.shas_before_last
    }

    /// The tokens of every assistant entry, the newest included: at a stop it may be an earlier reply, the judged one
    /// not yet written.
    pub fn shas_said(&self) -> Vec<String> {
        self.shas_before_last.iter().chain(&self.last_entry_shas).cloned().collect()
    }
}

/// The prose of an entry's items, blocks joined by newlines.
pub fn said(items: &[Item]) -> String {
    let prose = items.iter().filter_map(|item| match item {
        Item::Prose(block) => Some(block.text.as_str()),
        Item::Call { .. } => None,
    });
    prose.collect::<Vec<_>>().join("\n")
}

fn entry_of(value: &Value, trim: bool) -> Option<Entry> {
    if value.get("subtype").and_then(Value::as_str) == Some("stop_hook_summary") {
        return Some(Entry::StopSummary);
    }
    if let Some(shown) = shown_summary(value) {
        return Some(shown);
    }
    let named = value.get("type").and_then(Value::as_str).filter(|s| !s.is_empty());
    let typed = named.is_some();
    match named.or_else(|| value.get("message").and_then(|m| m.get("role")).and_then(Value::as_str)) {
        Some("user") => Some(Entry::User(user_entry(value, typed))),
        Some("assistant") => Some(Entry::Assistant { typed, items: items_of(content(value), trim) }),
        _ => None,
    }
}

fn items_of(content: Option<&Value>, trim: bool) -> Vec<Item> {
    let Some(Value::Array(blocks)) = content else {
        return content.map(assistant_blocks_of).unwrap_or_default().into_iter().map(Item::Prose).collect();
    };
    let mut items = Vec::new();
    for block in blocks {
        if is_type(block, "tool_use") {
            let name = block.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let input = block.get("input").unwrap_or(&Value::Null);
            let input = if trim { kept_input(&name, input) } else { input.clone() };
            items.push(Item::Call { id: block.get("id").cloned().unwrap_or(Value::Null), name, input });
        } else {
            items.extend(assistant_blocks_of(&Value::Array(vec![block.clone()])).into_iter().map(Item::Prose));
        }
    }
    items
}

fn shown_summary(value: &Value) -> Option<Entry> {
    let attachment = value.get("attachment").filter(|a| is_type(a, SHOWN_TYPE))?;
    let text = |key: &str| attachment.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
    let hook = text("hookName").or_else(|| text("hookEvent")).unwrap_or("");
    let pre = hook.strip_prefix("PreToolUse").is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
    let summary = text("content")?.strip_prefix(SUMMARY_PREFIX)?;
    let call_id = text("toolUseID")?;
    pre.then(|| Entry::Shown { call_id: call_id.to_string(), summary: jstext::trim(summary).to_string() })
}
