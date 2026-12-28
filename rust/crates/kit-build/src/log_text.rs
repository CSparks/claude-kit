//! One plain line for each entry of the build log, and the totals.

use kit_broker::slots::iso_time::iso_string;
use serde_json::Value;

use crate::log_entries::{Entry, Kind};

const MS_PER_SECOND: i64 = 1000;
const S_PER_MINUTE: i64 = 60;
const MIN_PER_HOUR: i64 = 60;
const ID_CHARS: usize = 8;
const NO_END: &str = "no end recorded";
/// The record of a shared build is that of the build which opened it, with this at its end.
const ROUND_SUFFIX: &str = "-round";
/// What the fields of `wait_by` mean.
const WAITS: [(&str, &str); 6] = [
    ("folder", "the build before it"),
    ("cores", "cores"),
    ("memory", "memory"),
    ("edit", "an edit"),
    ("admitted_edit", "an edit on its way"),
    ("quiet", "the quiet time after an edit"),
];

pub fn duration(ms: i64) -> String {
    let seconds = (ms + MS_PER_SECOND / 2) / MS_PER_SECOND;
    let (minutes, rest) = (seconds / S_PER_MINUTE, seconds % S_PER_MINUTE);
    match (minutes, rest) {
        _ if ms > 0 && ms < MS_PER_SECOND => "under 1 s".to_string(),
        (0, _) => format!("{seconds} s"),
        (MIN_PER_HOUR.., _) => format!("{} h {} min", minutes / MIN_PER_HOUR, minutes % MIN_PER_HOUR),
        (_, 0) => format!("{minutes} min"),
        _ => format!("{minutes} min {rest} s"),
    }
}

/// `text` as one line: a log line's text may hold what a terminal would act on.
fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn agent_or_session(session: &str, agent: &str) -> String {
    match (session, agent) {
        ("", "") => "someone unnamed".to_string(),
        (_, "") => format!("session {}", session.chars().take(ID_CHARS).collect::<String>()),
        _ => format!("agent {agent}"),
    }
}

fn writer(writer: &str) -> String {
    match writer.split_once('|') {
        Some(("round", _)) => "several agents".to_string(),
        Some((session, agent)) => agent_or_session(session, agent),
        None => agent_or_session(writer, ""),
    }
}

pub fn who(entry: &Entry) -> String {
    match entry.kind {
        Kind::Edit | Kind::Shell | Kind::Unheld => agent_or_session(entry.text("session"), entry.text("agent")),
        _ => writer(entry.text("writer")),
    }
}

/// `YYYY-MM-DD`, then `HH:MM:SS`.
pub fn date_and_clock(ms: i64) -> (String, String) {
    const DATE: usize = 10;
    const CLOCK: usize = 8;
    let iso = iso_string(ms);
    (iso.chars().take(DATE).collect(), iso.chars().skip(DATE + 1).take(CLOCK).collect())
}

pub fn waited_ms(entry: &Entry) -> Option<i64> {
    entry.get("waited_ms").as_i64()
}

fn build_wait(entry: &Entry) -> Option<String> {
    let waited = duration(waited_ms(entry)?);
    let by: Vec<(i64, &str)> =
        WAITS.iter().filter_map(|(key, what)| Some((entry.get("wait_by").get(key)?.as_i64().filter(|ms| *ms > 0)?, *what))).collect();
    Some(match by.as_slice() {
        [] => format!("waited {waited}"),
        [(_, what)] => format!("waited {waited} for {what}"),
        all => format!("waited {waited} ({})", all.iter().map(|(ms, what)| format!("{} for {what}", duration(*ms))).collect::<Vec<_>>().join(", ")),
    })
}

/// How long the compile took, `None` where the log does not say.
pub fn compile_ms(entry: &Entry) -> Option<i64> {
    use kit_broker::slots::iso_time::date_parse;
    Some(date_parse(entry.get("compile_end").as_str()?)? - date_parse(entry.get("compile_start").as_str()?)?)
}

/// Whether other builds shared its compile, and whether it compiled all the same.
pub fn shared(entry: &Entry) -> Option<bool> {
    entry.get("round").is_object().then(|| entry.get("compiled_again") == &Value::Bool(true))
}

/// `leader` names who asked for the build that compiled for the others.
fn compile(entry: &Entry, leader: impl Fn(&str) -> Option<String>) -> String {
    let took = compile_ms(entry).map(duration);
    let round = entry.get("round");
    let compiled = took.as_ref().map_or_else(String::new, |took| format!("compiled {took}, "));
    if !round.is_object() {
        return format!("{compiled}not shared");
    }
    if round["leads"] == true {
        return format!("{compiled}shared by {} builds, this one compiled", round["members"]);
    }
    let of = leader(round["id"].as_str().unwrap_or("")).unwrap_or_else(|| "an earlier build".to_string());
    let again = match (shared(entry), took) {
        (Some(true), Some(took)) => format!(" but compiled again, {took}"),
        (Some(true), None) => " but compiled again".to_string(),
        _ => String::new(),
    };
    format!("shared the compile of {of}{again}")
}

fn result(entry: &Entry) -> String {
    let mut said = plain(entry.text("result"));
    let failed_in = entry.text("failed_in");
    if !failed_in.is_empty() {
        said.push_str(&format!(" in the {}", plain(failed_in)));
    }
    if let Some(exit) = entry.get("exit").as_i64().filter(|exit| *exit != 0) {
        said.push_str(&format!(", exit {exit}"));
    }
    if !entry.text("error").is_empty() {
        said.push_str(&format!(": {}", plain(entry.text("error"))));
    }
    said
}

fn build(entry: &Entry, leader: impl Fn(&str) -> Option<String>) -> String {
    let told = if entry.is_open() { NO_END.to_string() } else { build_wait(entry).into_iter().chain([compile(entry, leader), result(entry)]).collect::<Vec<_>>().join("; ") };
    format!("`{}`: {told}", plain(entry.text("command")))
}

/// The build an edit's line names.
fn named(build: &Value) -> Option<String> {
    let command = build.get("command")?.as_str()?;
    Some(format!("`{}` of {}", plain(command), plain(&writer(build.get("writer").and_then(Value::as_str).unwrap_or("")))))
}

/// The build the edit met first, and the one that held it last when that is another.
fn builds_of(entry: &Entry) -> String {
    let of = |line: &Option<Value>| line.as_ref().and_then(|line| line.get("build")).cloned().unwrap_or(Value::Null);
    let (first, last) = (of(&entry.start), of(&entry.end));
    let record = |build: &Value| build.get("record").and_then(Value::as_str).unwrap_or("").trim_end_matches(ROUND_SUFFIX).to_string();
    let last = Some(&last).filter(|last| record(last) != record(&first));
    [Some(&first), last].into_iter().flatten().filter_map(named).collect::<Vec<_>>().join(", then ")
}

/// `what` is the edit or the command that met the build.
fn held(entry: &Entry, what_met: &str) -> String {
    let (builds, waited) = (builds_of(entry), waited_ms(entry).unwrap_or(0));
    let what = match (entry.is_open(), waited > 0, builds.is_empty()) {
        (true, ..) => format!("waits for {builds}"),
        (false, true, false) => format!("waited {} for {builds}", duration(waited)),
        (false, true, true) => format!("waited {}", duration(waited)),
        (false, false, false) => format!("did not wait beside {builds}"),
        (false, false, true) => "did not wait".to_string(),
    };
    let others: Vec<&str> = entry.get("other").as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let others = if others.is_empty() { String::new() } else { format!(" ({})", plain(&others.join(", "))) };
    let ended = if entry.is_open() { NO_END.to_string() } else { plain(entry.text("outcome")) };
    format!("{what_met}: {what}; {ended}{others}")
}

fn unheld(entry: &Entry) -> String {
    let beside = builds_of(entry);
    format!("`{}` ran beside {beside}; not held, since what it writes cannot be told", plain(entry.text("command")))
}

pub fn line(entry: &Entry, leader: impl Fn(&str) -> Option<String>) -> String {
    let told = match entry.kind {
        Kind::Build => format!("{}, {}", plain(&who(entry)), build(entry, leader)),
        Kind::Edit => format!("{}, {}", plain(&who(entry)), held(entry, &format!("edit of {}", plain(entry.text("file"))))),
        Kind::Shell => format!("{}, {}", plain(&who(entry)), held(entry, &format!("command `{}`", plain(entry.text("command"))))),
        Kind::Unheld => format!("{}, {}", plain(&who(entry)), unheld(entry)),
        Kind::HandedOver => format!("`{}`: given to the Node runner: {}", plain(entry.text("command")), plain(entry.text("why"))),
        Kind::FellBack => format!("a build went to the Node runner: {}", plain(entry.text("why"))),
    };
    format!("{}  {}  {told}", date_and_clock(entry.at_ms).1, plain(entry.text("project")))
}

/// What the entry counts as in the totals.
fn ending(entry: &Entry) -> String {
    let said = match entry.kind {
        _ if entry.is_open() => return format!("with {NO_END}"),
        Kind::Edit | Kind::Shell => entry.text("outcome"),
        _ => entry.text("result"),
    };
    ["landed", "ran", "refused"].into_iter().find(|word| said.starts_with(word)).map_or_else(|| plain(said), str::to_string)
}

/// Whether it did not go as asked.
pub fn went_wrong(entry: &Entry) -> bool {
    match entry.kind {
        Kind::HandedOver | Kind::Unheld => false,
        Kind::FellBack => true,
        _ => !["ok", "landed", "ran"].contains(&ending(entry).as_str()),
    }
}

fn counted(entries: &[&Entry]) -> String {
    let mut counts: Vec<(String, usize)> = ["ok", "landed", "ran", "failed", "refused"].map(|word| (word.to_string(), 0)).into();
    let mut open = 0;
    for entry in entries {
        if entry.is_open() {
            open += 1;
            continue;
        }
        let word = ending(entry);
        match counts.iter_mut().find(|(one, _)| *one == word) {
            Some((_, count)) => *count += 1,
            None => counts.push((word, 1)),
        }
    }
    counts.push((format!("with {NO_END}"), open));
    counts.iter().filter(|(_, count)| *count > 0).map(|(word, count)| format!("{count} {word}")).collect::<Vec<_>>().join(", ")
}

fn number(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

fn waits(entries: &[&Entry]) -> String {
    let waits: Vec<i64> = entries.iter().filter_map(|entry| waited_ms(entry)).collect();
    format!("waited {} in all, {} the longest", duration(waits.iter().sum()), duration(waits.iter().copied().max().unwrap_or(0)))
}

pub fn totals(entries: &[&Entry]) -> Vec<String> {
    let of = |kind: Kind| entries.iter().copied().filter(|entry| entry.kind == kind).collect::<Vec<&Entry>>();
    let (builds, edits, handed, fell) = (of(Kind::Build), of(Kind::Edit), of(Kind::HandedOver).len(), of(Kind::FellBack).len());
    let mut said = Vec::new();
    if !builds.is_empty() {
        let shares: Vec<bool> = builds.iter().filter_map(|entry| shared(entry)).collect();
        let compiled = duration(builds.iter().filter_map(|entry| compile_ms(entry)).sum());
        said.push(format!("{}: {}", number(builds.len(), "build"), counted(&builds)));
        said.push(format!("builds {}; compiled {compiled} in all; {} shared a compile, {} of them compiled again", waits(&builds), shares.len(), shares.iter().filter(|again| **again).count()));
    }
    if !edits.is_empty() {
        said.push(format!("{} held or refused, or let in beside a build: {}", number(edits.len(), "edit"), counted(&edits)));
        said.push(format!("edits {}", waits(&edits)));
    }
    let (shells, unheld) = (of(Kind::Shell), of(Kind::Unheld).len());
    if !shells.is_empty() {
        said.push(format!("{} held or refused beside a build: {}", number(shells.len(), "shell command"), counted(&shells)));
        said.push(format!("shell commands {}", waits(&shells)));
    }
    if unheld > 0 {
        said.push(format!("{} of unknown writes ran beside a build, not held", number(unheld, "shell command")));
    }
    if handed > 0 {
        said.push(format!("{} handed to the Node runner, whose builds this log does not hold", number(handed, "call")));
    }
    if fell > 0 {
        said.push(format!("{} went to the Node runner because the Rust one was missing", number(fell, "call")));
    }
    said
}
