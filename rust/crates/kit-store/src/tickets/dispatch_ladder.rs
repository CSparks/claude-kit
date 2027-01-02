//! The kit's model capability table (scripts/dispatch-ladder.mjs): `.ai/config.yml` of the ladder root.

use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::time::MS_PER_DAY;
use kit_base::Env;
use regex::Regex;
use serde_json::{Map, Value};

use super::js_text::{date_parse, lines_with_offsets, locale_compare, JS_SPACE};
use crate::kit_data::kit_data_text;

pub const FRESHNESS_DAYS: u64 = 14;

/// `CLAUDE_KIT_LADDER_ROOT`, else the kit root the caller runs from.
pub fn ladder_root<'a>(env: &'a Env, kit_root: &'a str) -> &'a str {
    env.non_empty("CLAUDE_KIT_LADDER_ROOT").unwrap_or(kit_root)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ladder {
    /// Job name to its row, both in file order.
    pub jobs: Map<String, Value>,
    /// Ticket type to job name.
    pub default_job: Map<String, Value>,
    /// Lower-cased family to model id.
    pub aliases: Map<String, Value>,
    pub refresh_days: u64,
    pub agent_size: AgentSize,
}

/// The context sizes, in tokens, that bound an agent (KIT-D254); a size the table does not set bounds nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentSize {
    /// From here a resume with a new job is refused.
    pub no_new_work: Option<u64>,
    /// From here the agent is told to finish its step and end.
    pub wind_down: Option<u64>,
}

static NO_NEW_WORK: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^ {4}no_new_work_tokens:[ \t]*([0-9]+)").ok());
static WIND_DOWN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^ {4}wind_down_tokens:[ \t]*([0-9]+)").ok());

fn parse_agent_size(block: &str) -> AgentSize {
    let read = |pattern: &Option<Regex>| pattern.as_ref().and_then(|p| p.captures(block)).and_then(|c| c[1].parse().ok());
    AgentSize { no_new_work: read(&NO_NEW_WORK), wind_down: read(&WIND_DOWN) }
}

fn ends_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// The text under the first `header:` line, taking lines while `belongs` accepts them; a `\r` ends the block.
fn block_under<'a>(text: &'a str, header: &str, belongs: impl Fn(&str) -> bool) -> &'a str {
    let start = lines_with_offsets(text).find_map(|(at, line)| {
        let tail = line.strip_prefix(header)?;
        let end = at + line.len();
        (tail.chars().all(|c| c == ' ' || c == '\t') && text[end..].starts_with('\n')).then_some(end + 1)
    });
    let Some(start) = start else { return "" };
    let mut end = start;
    while end < text.len() {
        let rest = &text[end..];
        let line = &rest[..rest.find(ends_line).unwrap_or(rest.len())];
        if line.is_empty() {
            if !rest.starts_with('\n') {
                break;
            }
            end += 1;
            continue;
        }
        if !belongs(line) {
            break;
        }
        end += line.len();
        if !text[end..].starts_with('\n') {
            break;
        }
        end += 1;
    }
    &text[start..end]
}

fn sub_block<'a>(body: &'a str, key: &str) -> &'a str {
    block_under(body, &format!("  {key}:"), |line| line.starts_with("    ") || line.trim_start_matches([' ', '\t']).starts_with('#'))
}

fn unquote(text: &str) -> &str {
    let text = jstext::trim(text);
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

static ROW: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^ {4}([A-Za-z0-9_-]+):[ \t]*$").ok());
static FIELD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^ {6}([A-Za-z0-9_]+):[ \t]*([^\r\u{2028}\u{2029}]*)$").ok());
static COMMENT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[ \t]+#[^\r\u{2028}\u{2029}]*$").ok());
static DEFAULT_ROW: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!(r#"(?m)^ {{4}}("[^"]+"|'[^']+'|[A-Za-z0-9_*-]+):{JS_SPACE}*([A-Za-z0-9_-]+)"#)).ok()
});
static ALIAS_ROW: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(&format!(r"(?m)^ {{4}}([A-Za-z0-9_-]+):{JS_SPACE}*([A-Za-z0-9_.-]+)")).ok());
static REFRESH: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)^ {2}refresh_days:[ \t]*([0-9]+)").ok());

fn parse_jobs(block: &str) -> Map<String, Value> {
    let mut jobs = Map::new();
    let mut current: Option<String> = None;
    let (Some(row), Some(field), Some(comment)) = (ROW.as_ref(), FIELD.as_ref(), COMMENT.as_ref()) else { return jobs };
    for line in block.split('\n') {
        if let Some(found) = row.captures(line) {
            current = Some(found[1].to_string());
            jobs.insert(found[1].to_string(), Value::Object(Map::new()));
            continue;
        }
        let Some(found) = field.captures(line) else { continue };
        let Some(entry) = current.as_ref().and_then(|name| jobs.get_mut(name)).and_then(Value::as_object_mut) else { continue };
        let stripped = comment.replace(&found[2], "");
        let value = match unquote(&stripped) {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            text => Value::from(text),
        };
        entry.insert(found[1].to_string(), value);
    }
    jobs
}

pub fn parse_ladder(config: &str) -> Ladder {
    let body = block_under(config, "dispatch:", |line| line.starts_with([' ', '\t']));
    let pairs = |key: &str, pattern: &Option<Regex>, name: fn(&str) -> String| -> Map<String, Value> {
        let block = sub_block(body, key);
        pattern.iter().flat_map(|p| p.captures_iter(block)).map(|c| (name(&c[1]), Value::from(&c[2]))).collect()
    };
    let refresh = REFRESH.as_ref().and_then(|p| p.captures(body)).and_then(|c| c[1].parse().ok());
    Ladder {
        jobs: parse_jobs(sub_block(body, "jobs")),
        default_job: pairs("default_job", &DEFAULT_ROW, |key| unquote(key).to_string()),
        aliases: pairs("aliases", &ALIAS_ROW, str::to_lowercase),
        refresh_days: refresh.unwrap_or(FRESHNESS_DAYS),
        agent_size: parse_agent_size(sub_block(body, "agent_size")),
    }
}

/// The table of the kit at `kit_root`, read as kit data by the code at `code_root`. Parsed again only when its text changed.
pub fn read_ladder(code_root: &str, kit_root: &str, env: &Env) -> std::io::Result<Ladder> {
    static PARSED: Mutex<Option<(String, Ladder)>> = Mutex::new(None);
    let text = kit_data_text(code_root, kit_root, &[".ai", "config.yml"], env)?;
    let mut parsed = PARSED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, ladder)) = parsed.as_ref().filter(|(of, _)| *of == text) {
        return Ok(ladder.clone());
    }
    let ladder = parse_ladder(&text);
    *parsed = Some((text, ladder.clone()));
    Ok(ladder)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Freshness {
    pub newest: String,
    pub oldest: String,
    pub oldest_job: String,
    /// Age of the oldest row.
    pub age_days: i64,
}

/// The newest and oldest row evidence dates; `None` when no row is dated.
pub fn capability_freshness(ladder: &Ladder, now_ms: i64) -> Option<Freshness> {
    let mut dated: Vec<(&String, &str, i64)> = ladder
        .jobs
        .iter()
        .filter_map(|(job, row)| {
            let date = row.get("evidence")?.as_str()?;
            Some((job, date, date_parse(date)?))
        })
        .collect();
    dated.sort_by(|a, b| locale_compare(a.1, b.1));
    let (oldest, newest) = (dated.first()?, dated.last()?);
    Some(Freshness {
        newest: newest.1.to_string(),
        oldest: oldest.1.to_string(),
        oldest_job: oldest.0.clone(),
        age_days: (now_ms - oldest.2).div_euclid(MS_PER_DAY),
    })
}

/// The warning for a project config that carries its own `dispatch:` block.
pub fn dispatch_drift(project_root: &str, kit_root: &str, cwd: &str) -> Option<String> {
    let style = Style::native();
    if jspath::resolve(style, cwd, &[project_root]) == jspath::resolve(style, cwd, &[kit_root]) {
        return None;
    }
    let config = std::fs::read(jspath::join(style, &[project_root, ".ai", "config.yml"])).ok()?;
    let config = String::from_utf8_lossy(&config);
    let has = lines_with_offsets(&config).any(|(_, line)| line.starts_with("dispatch:"));
    has.then(|| DRIFT_WARNING.to_string())
}

const DRIFT_WARNING: &str = ".ai/config.yml carries a `dispatch:` block — ignored: model routing lives only in the kit capability table (KIT-D079, KIT-D080). Delete the block.";
