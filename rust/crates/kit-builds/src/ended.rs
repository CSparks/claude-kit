//! `builds --ended [N]`: the last N runs that ended, of this checkout, those above it and its submodules, oldest first.

use kit_broker::builds::detached_run::run_roots;
use kit_broker::finished_log::{read_finished, Finished};
use kit_broker::js_value;
use kit_store::command::{Answer, Call};

use crate::record::{join, Record};
use crate::run::MISSING;

const DEFAULT_COUNT: f64 = 10.0;
const COMMAND_CHARS: usize = 70;
const MS_PER_SECOND: f64 = 1000.0;

fn cut(command: &str) -> String {
    let flat = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > COMMAND_CHARS { format!("{}...", flat.chars().take(COMMAND_CHARS).collect::<String>()) } else { flat }
}

fn line(root: &str, ended: &Finished) -> String {
    let record = Record::read(root, &ended.job);
    let took = record.as_ref().filter(|record| !record.text("endedAt").is_empty()).map(|record| ((record.time("endedAt") - record.time("startedAt")) as f64 / MS_PER_SECOND).round().to_string());
    let command = record.map_or_else(|| "-".to_string(), |record| cut(record.text("command")));
    format!("{}  {}  {} s  {}  {command}", ended.job, ended.verdict, took.as_deref().unwrap_or("-"), ended.agent.as_deref().unwrap_or("-"))
}

/// `given` is the word after `--ended`.
pub fn answer(call: &Call, given: Option<&str>) -> Answer {
    let count = given.map_or(DEFAULT_COUNT, js_value::text_number);
    if !js_value::is_integer(count) || count < 1.0 {
        return Answer { stdout: String::new(), stderr: "usage: builds --ended [N]  (the last N ended runs, default 10)\n".to_string(), code: MISSING };
    }
    let roots = run_roots(&call.cwd, &call.env);
    let mut ended: Vec<(&String, Finished)> = Vec::new();
    for root in &roots {
        ended.extend(read_finished(&join(&[root, "target", "broker"])).into_iter().filter(|one| one.job.starts_with("run-")).map(|one| (root, one)));
    }
    ended.sort_by(|(_, a), (_, b)| a.ts.cmp(&b.ts));
    let last = &ended[ended.len().saturating_sub(count as usize)..];
    let text = if last.is_empty() { format!("builds --ended: no ended runs recorded under {}", roots.join(", ")) } else { last.iter().map(|(root, one)| line(root, one)).collect::<Vec<_>>().join("\n") };
    Answer { stdout: format!("{text}\n"), ..Answer::default() }
}
