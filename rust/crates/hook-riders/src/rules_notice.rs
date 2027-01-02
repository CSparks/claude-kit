//! Shows the rules of a kind of work when the work begins: those of tier 2 in the kit's register whose act, project and
//! reader hold, each once for a session or an agent. Rules an agent starts with are not shown to it again, and those of a
//! refused call come with the reader's next one. Advisory: it refuses nothing.

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_reply_rules::stop::{field, session};
use kit_base::paths::{adopted, git_root};
use kit_base::{jspath, paths};
use kit_store::dispatch::turn_text::is_system_notice;
use kit_store::exclusions::path_excluded;
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::rules::render::at_start;
use kit_store::rules::shown::Shown;
use kit_store::rules::{reader_of, Act, Project, Reader, Register, Rule};
use kit_store::tickets::model_tag::Definitions;
use regex::Regex;
use serde_json::Value;

use crate::session_words::of_prompt;

const CHECK_ID: &str = "rules-notice";
const NIGHT_FROM: i64 = 23;
const NIGHT_TO: i64 = 9;
const HOUR_MS: i64 = 3_600_000;
const HOURS: i64 = 24;
/// The store's own files are written by `t` and `cap`.
const STORE: &str = "/.ai/";

pub struct RulesNotice;

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).expect("fixed pattern"));
    };
}

/// A command word stands where a shell takes one: at the start, or after what parts two commands.
macro_rules! command {
    ($name:ident, $text:literal) => {
        pattern!($name, concat!(r"(?im)(?:^|[;&|(]|\bdo\b|\bthen\b)\s*(?:[A-Z_]+=\S*\s+)*(?:", $text, ")"));
    };
}

command!(BUILDS, r"cargo\s+(?:\+\S+\s+)?(?:build|check|test|run|clippy|bench|rustc|nextest)\b|builds\s+--run\b|cmake\b|ctest\b|msbuild\b|npx?\s+(?:run|test|vitest|tsc|jest)\b|pnpm\s+(?:run|test|build)\b|pytest\b|node\s+\S*\.test\.");
command!(COMMITS, r"git\s+(?:-C\s+\S+\s+)?(?:commit|push|pull|merge|rebase|cherry-pick|stash)\b");
command!(RECORDS, r"t\s+(?:decide|new|note|notes|request|epic|question|triage|revise)\b|cap\s");
command!(FAULTS, r"cap\s+(?:bug|feature)\b");
command!(RUNS, r"cargo\s+run\b|start\s|Start-Process\b|(?:\S*/)?[\w.-]+\.exe\b");
command!(HAND_OFFS, r"t\s+(?:uat|receipt)\b");
pattern!(MEASURES, r"(?i)\b(?:benchmarks?|benchmarking|bench|perf|performance|profiling|fps|frame[ -]?(?:time|rate)s?|probe)\b");
pattern!(PICTURES, r"(?i)\b(?:assets?|mesh(?:es)?|textures?|materials?|shaders?|screenshots?|renders?|rendering|geometry|3d models?|silhouettes?)\b");
pattern!(ANALYSES, r"(?i)\b(?:analy[sz]e|analysis|audit|review|critique|investigate)\b");
pattern!(ASKS,r"(?i)\b(?:questionnaires?|ask me|AskUserQuestion)\b");
pattern!(SWEEPS, r"(?i)\bcommit\b.{0,20}\bpush\b|\bpush (?:it|them|everything|all)\b");
pattern!(IMAGE, r"(?i)\.(?:png|jpe?g|webp|bmp|gif)$");
pattern!(ART_FILE, r"(?i)(?:^|[/_.-])(?:assets?|mesh(?:es|kit)?|models?|textures?|materials?|shaders?|render(?:er|ing)?)(?:[/_.-]|$)");

fn is_night(call: &Call) -> bool {
    let hour = (call.clock.now_ms + i64::from(call.clock.utc_offset_secs) * 1000).div_euclid(HOUR_MS).rem_euclid(HOURS);
    !(NIGHT_TO..NIGHT_FROM).contains(&hour)
}

/// What a text is about, whoever wrote it.
fn subjects(text: &str) -> impl Iterator<Item = Act> + '_ {
    [(&*MEASURES, Act::Measure), (&*PICTURES, Act::Picture)].into_iter().filter(|(words, _)| words.is_match(text)).map(|(_, act)| act)
}

fn of_command(command: &str) -> Vec<Act> {
    let begun = [(&*BUILDS, Act::Build), (&*COMMITS, Act::Commit), (&*RECORDS, Act::Record), (&*FAULTS, Act::Fault), (&*RUNS, Act::Run), (&*HAND_OFFS, Act::HandOff)];
    let is_measured = MEASURES.is_match(command) && (BUILDS.is_match(command) || RUNS.is_match(command));
    begun.into_iter().filter(|(words, _)| words.is_match(command)).map(|(_, act)| act).chain(is_measured.then_some(Act::Measure)).collect()
}

fn of_edit(call: &Call, file: &str) -> Vec<Act> {
    let file = jspath::slashed(file);
    if file.contains(STORE) {
        return Vec::new();
    }
    let root = paths::git_root(jspath::dirname(jspath::Style::native(), &file).as_str(), &call.env);
    let is_kit = !root.is_empty() && is_kit_checkout(std::path::Path::new(&root));
    let below = file.strip_prefix(&jspath::slashed(&root)).unwrap_or(&file);
    std::iter::once(Act::Edit).chain(is_kit.then_some(Act::KitEdit)).chain(ART_FILE.is_match(below).then_some(Act::Picture)).collect()
}

fn of_message(call: &Call, prompt: &str) -> Vec<Act> {
    let mut acts: Vec<Act> = is_night(call).then_some(Act::Night).into_iter().collect();
    if is_system_notice(prompt) {
        acts.push(Act::Report);
    } else if let Some(message) = of_prompt(prompt) {
        acts.extend(subjects(&message.text));
        let asked = [(&*ANALYSES, Act::Analysis), (&*ASKS, Act::Question), (&*SWEEPS, Act::Commit)];
        acts.extend(asked.into_iter().filter(|(words, _)| words.is_match(&message.text)).map(|(_, act)| act));
    }
    acts
}

/// The kinds of work this event begins.
fn begun(call: &Call) -> Vec<Act> {
    let text = |key: &str| call.payload.tool_input().get(key).and_then(Value::as_str).unwrap_or("");
    match (call.event(), call.payload.tool_name()) {
        (Event::UserPromptSubmit, _) => of_message(call, field(call, "prompt")),
        (Event::PostToolUse, _) => vec![Act::Report],
        (_, "Agent" | "Task") => std::iter::once(Act::Dispatch).chain(subjects(text("description"))).chain(subjects(text("prompt"))).collect(),
        (_, "Bash" | "PowerShell") => of_command(call.payload.command()),
        (_, "Read") => IMAGE.is_match(text("file_path")).then_some(Act::Picture).into_iter().collect(),
        (_, "AskUserQuestion" | "request_user_input") => vec![Act::Question],
        _ => of_edit(call, ["file_path", "notebook_path"].map(text).into_iter().find(|path| !path.is_empty()).unwrap_or("")),
    }
}

/// How a shown rule is remembered: one of the night comes back the next night.
fn mark(rule: &Rule, call: &Call) -> String {
    match rule.acts[..] {
        [Act::Night] => format!("{}@{}", rule.id, (call.clock.now_ms + i64::from(call.clock.utc_offset_secs) * 1000 - NIGHT_TO * HOUR_MS).div_euclid(HOURS * HOUR_MS)),
        _ => rule.id.clone(),
    }
}

fn message(rules: &[&Rule]) -> String {
    let mut topics: Vec<&str> = Vec::new();
    for rule in rules {
        if !topics.contains(&rule.topic.as_str()) {
            topics.push(&rule.topic);
        }
    }
    let commands: Vec<String> = topics.iter().map(|topic| format!("`q rules {topic}`")).collect();
    let lines: Vec<String> = rules.iter().map(|rule| format!("- {}", rule.line)).collect();
    format!("RULES FOR THIS WORK, shown once (in full, with his words: {}):\n{}", commands.join(", "), lines.join("\n"))
}

impl Check for RulesNotice {
    fn name(&self) -> &'static str {
        CHECK_ID
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let (session, agent) = (session(call), call.agent());
        if call.event() == Event::PostToolUse && !agent.is_empty() {
            return Ok(Answer::pass());
        }
        let mut shown = Shown::read(&call.env, session, &agent);
        let mut acts = begun(call);
        acts.extend(shown.refused.then_some(Act::Block));
        // The session's project: a call may act in another one.
        let root = git_root(&call.cwd, &call.env);
        if acts.is_empty() || !adopted(&root) || path_excluded(&root, CHECK_ID, ".") {
            return Ok(Answer::pass());
        }
        let definitions = Definitions { env: &call.env, kit_root: &call.kit_root };
        let reader = if agent.is_empty() { Reader::Main } else { reader_of(&definitions, &root, call.payload.agent_type()) };
        let register = Register::read(&call.kit_root)?;
        let project = LazyLock::new(|| Project::of(&root, &call.kit_root));
        let is_due = |rule: &&Rule| {
            rule.tier == 2 && rule.is_shown_by(&acts) && rule.is_for(reader) && !at_start(rule, reader) && !shown.rules.contains(&mark(rule, call)) && project.holds(rule.project)
        };
        let due: Vec<&Rule> = register.rules.iter().filter(is_due).collect();
        if due.is_empty() && !shown.refused {
            return Ok(Answer::pass());
        }
        let marks: Vec<String> = due.iter().map(|rule| mark(rule, call)).collect();
        shown.rules.extend(marks);
        shown.refused = false;
        shown.keep(&call.env, session, &agent);
        Ok(if due.is_empty() { Answer::pass() } else { Answer::pass().context(message(&due)) })
    }
}
