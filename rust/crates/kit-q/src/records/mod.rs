//! `q records`: the raw records of Claude Code's transcripts by type, tool, hook and time, as lines, as they are written, or
//! counted by one of their properties. `q session` and `q said` read what was said; this reads everything else too.

mod files;
mod record;

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::time::Instant;

use kit_base::iso_time::iso_string;
use kit_base::local_files;
use kit_base::time::span_ms;
use regex::Regex;
use serde_json::json;

use crate::ctx::Ctx;
use crate::limits::{budget_ms, deadline};
use crate::text::{first_units, seconds, words};
use crate::Stop;
use files::{all, Transcript};
use record::{Reader, Record};

const USAGE: &str = "usage: q records [<session or agent id> | <file.jsonl> …] [--project <part of its folder>] [--agents] [--since 2h]
         [--type assistant,hook_success] [--tool Bash,Edit] [--hook PreToolUse] [--match <regex>] [--failed]
         [--by type|tool|hook|hour|day|session|agent|model] [--limit N, 0 for all] [--json]";
const DEFAULT_SINCE: &str = "24h";
const DEFAULT_LIMIT: usize = 40;
const TEXT_UNITS: usize = 160;
const ID_UNITS: usize = 8;
/// `2026-12-30T17`, and the day alone.
const HOUR_UNITS: usize = 13;
const DAY_UNITS: usize = 10;
const SECOND_UNITS: usize = 19;
/// What stands before a time in a line of a transcript.
const TIME: &str = "\"timestamp\":\"";
/// Lines read between two looks at the clock.
const LINES_A_LOOK: usize = 1024;

#[derive(Default)]
struct Asked {
    named: Vec<String>,
    project: Option<String>,
    agents: bool,
    since_ms: Option<i64>,
    types: Vec<String>,
    tools: Vec<String>,
    hook: Option<String>,
    matching: Option<Regex>,
    failed: bool,
    by: Option<By>,
    limit: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Type,
    Tool,
    Hook,
    Hour,
    Day,
    Session,
    Agent,
    Model,
}

impl By {
    fn named(word: &str) -> Option<By> {
        Some(match word {
            "type" => By::Type,
            "tool" => By::Tool,
            "hook" => By::Hook,
            "hour" => By::Hour,
            "day" => By::Day,
            "session" => By::Session,
            "agent" => By::Agent,
            "model" => By::Model,
            _ => return None,
        })
    }

    /// What a record counts to. One with several tools counts to each, one without the property to none.
    fn keys(self, record: &Record, transcript: &Transcript) -> Vec<String> {
        let key = match self {
            By::Tool => return record.tools.clone(),
            By::Type if record.kind.is_empty() => record.main.clone(),
            By::Type => format!("{}/{}", record.main, record.kind),
            By::Hook => record.hook.clone(),
            By::Hour => first_units(&record.at, HOUR_UNITS),
            By::Day => first_units(&record.at, DAY_UNITS),
            By::Session => transcript.session.clone(),
            By::Agent => transcript.agent.clone().unwrap_or_else(|| format!("{} (the session's own)", transcript.session)),
            By::Model => record.model.clone(),
        };
        if key.is_empty() { Vec::new() } else { vec![key] }
    }

    fn is_time(self) -> bool {
        matches!(self, By::Hour | By::Day)
    }
}

fn list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

fn asked(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().filter(|value| !value.is_empty()).ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--agents" => asked.agents = true,
            "--failed" => asked.failed = true,
            "--project" => asked.project = Some(value()?.clone()),
            "--type" => asked.types = list(value()?),
            "--tool" => asked.tools = list(value()?),
            "--hook" => asked.hook = Some(value()?.clone()),
            "--since" => {
                let span = value()?;
                asked.since_ms = Some(span_ms(span).ok_or_else(|| format!("--since takes a number with s, m, h or d, not '{span}'"))?);
            }
            "--match" => asked.matching = Some(Regex::new(value()?).map_err(|why| format!("--match: {why}"))?),
            "--by" => {
                let word = value()?;
                asked.by = Some(By::named(word).ok_or_else(|| format!("--by does not take '{word}'"))?);
            }
            "--limit" => {
                let count = value()?;
                asked.limit = Some(count.parse().map_err(|_| format!("--limit takes a whole number, not '{count}'"))?);
            }
            _ if arg.starts_with("--") => return Err(format!("'records' does not take {arg}")),
            _ => asked.named.push(arg.clone()),
        }
    }
    Ok(asked)
}

impl Asked {
    /// The transcripts to read, the one changed first at the front.
    fn transcripts(&self, ctx: &Ctx, from_ms: Option<i64>) -> Result<Vec<Transcript>, String> {
        let is_path = |named: &&String| named.ends_with(".jsonl") || named.contains(['/', '\\']);
        let (paths, ids): (Vec<_>, Vec<_>) = self.named.iter().partition(is_path);
        let mut found = paths.into_iter().map(|path| Transcript::at(ctx, path)).collect::<Result<Vec<_>, _>>()?;
        if !ids.is_empty() || self.named.is_empty() {
            let mut every = all(ctx, self.project.as_deref());
            for id in &ids {
                let id = id.trim_start_matches("agent-");
                if !every.iter().any(|one| one.id().starts_with(id)) {
                    return Err(format!("no transcript of a session or an agent begins with '{id}'"));
                }
            }
            every.retain(|one| {
                let is_named = |id: &&String| {
                    let id = id.trim_start_matches("agent-");
                    one.id().starts_with(id) || self.agents && one.session.starts_with(id)
                };
                if ids.is_empty() { self.agents || one.agent.is_none() } else { ids.iter().any(is_named) }
            });
            found.extend(every);
        }
        found.retain(|one| from_ms.is_none_or(|from| one.changed_ms >= from as f64));
        found.sort_by(|a, b| a.changed_ms.total_cmp(&b.changed_ms));
        Ok(found)
    }

    /// False for a line that cannot be wanted, by its text alone. The line of a call is kept, as its result names only its id.
    fn may_want(&self, line: &str, from: &str) -> bool {
        let names = |word: &String| line.contains(&format!("\"{word}\""));
        let has_tool = self.tools.is_empty() || line.contains("\"tool_result\"") || self.tools.iter().any(names);
        let is_call = line.contains("\"tool_use\"");
        let is_new = || line.match_indices(TIME).any(|(at, _)| line.as_bytes()[at + TIME.len()..] >= *from.as_bytes());
        has_tool && (from.is_empty() || is_call || is_new()) &&(self.types.is_empty() || is_call || self.types.iter().any(names)) && self.hook.as_ref().is_none_or(|hook| line.contains(hook))
    }

    fn wants(&self, record: &Record, from: &str) -> bool {
        record.at.as_str() >= from
            && (self.types.is_empty() || self.types.iter().any(|word| *word == record.main || *word == record.kind))
            && (self.tools.is_empty() || self.tools.iter().any(|tool| record.tools.contains(tool)))
            && self.hook.as_ref().is_none_or(|hook| record.hook.contains(hook) || record.hook_event.contains(hook))
            && (!self.failed || record.is_error)
            && self.matching.as_ref().is_none_or(|matching| matching.is_match(&record.text))
    }
}

/// What was read, beside the records themselves.
#[derive(Default)]
struct Told {
    matching: usize,
    counts: HashMap<String, usize>,
    /// Time and text of each record, those of a file in its order.
    lines: Vec<(String, String)>,
    /// Lines that are no record.
    unread: usize,
    faults: Vec<String>,
    /// Transcripts read when the time ran out.
    stopped: Option<usize>,
}

fn told_line(record: &Record, transcript: &Transcript) -> String {
    let named = [record.kind.as_str(), &record.hook, &record.tools.join(",")].into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let failed = if record.is_error { " FAILED" } else { "" };
    let text = first_units(&words(&first_units(&record.text, TEXT_UNITS * 4)).collect::<Vec<_>>().join(" "), TEXT_UNITS);
    let (id, at) = (first_units(transcript.id(), ID_UNITS), first_units(&record.at, SECOND_UNITS).replace('T', " "));
    format!("{at}  {id}  {}{}{named}{failed}  {text}", record.main, if named.is_empty() { "" } else { " " })
}

impl Told {
    fn read(&mut self, asked: &Asked, transcript: &Transcript, from: &str, raw: bool, limit: usize, until: Instant) -> std::io::Result<bool> {
        let mut file = BufReader::new(local_files::open(&transcript.path)?);
        let (mut reader, mut bytes, mut read, first) = (Reader::default(), Vec::new(), 0, self.lines.len());
        while file.read_until(b'\n', &mut bytes)? > 0 {
            read += 1;
            if read % LINES_A_LOOK == 0 && Instant::now() > until {
                return Ok(false);
            }
            let line = std::str::from_utf8(&bytes).map(str::trim_end);
            match line.map(|line| (line, if asked.may_want(line, from) { Some(reader.read(line)) } else { None })) {
                Ok((line, Some(Ok(record)))) if asked.wants(&record, from) => {
                    self.matching += 1;
                    match asked.by {
                        Some(by) => by.keys(&record, transcript).into_iter().for_each(|key| *self.counts.entry(key).or_default() += 1),
                        None => self.lines.push((record.at.clone(), if raw { line.to_string() } else { told_line(&record, transcript) })),
                    }
                    if limit > 0 && self.lines.len() - first >= limit * 2 {
                        let surplus = self.lines.len() - limit;
                        self.lines.drain(first..surplus.max(first));
                    }
                }
                Ok((line, Some(Err(_)))) if !line.is_empty() => self.unread += 1,
                Err(_) => self.unread += 1,
                _ => {}
            }
            bytes.clear();
        }
        Ok(true)
    }

    fn counted(&self, by: By, limit: usize, json: bool) -> String {
        let mut counts: Vec<(&String, &usize)> = self.counts.iter().collect();
        counts.sort_by(|a, b| if by.is_time() { a.0.cmp(b.0) } else { b.1.cmp(a.1).then(a.0.cmp(b.0)) });
        let kept = if limit == 0 { counts.len() } else { limit.min(counts.len()) };
        // The newest hours are the ones asked for.
        let kept = if by.is_time() { &counts[counts.len() - kept..] } else { &counts[..kept] };
        if json {
            let rows: Vec<_> = kept.iter().map(|(key, count)| json!({ "key": key, "count": count })).collect();
            return format!("{}\n", json!(rows));
        }
        let more = if kept.len() < counts.len() { format!("  ({} more; --limit 0 for all)\n", counts.len() - kept.len()) } else { String::new() };
        kept.iter().map(|(key, count)| format!("{count:>8}  {key}\n")).collect::<String>() + &more
    }
}

/// What the command prints, and what it says beside that.
pub fn records(ctx: &Ctx, args: &[String], json: bool, now_ms: i64) -> Result<(String, Vec<String>), Stop> {
    let misused = |why: String| Stop::message(format!("{why}\n{USAGE}"));
    let mut asked = asked(args).map_err(misused)?;
    if asked.named.is_empty() && asked.since_ms.is_none() {
        asked.since_ms = span_ms(DEFAULT_SINCE);
    }
    let from_ms = asked.since_ms.map(|span| now_ms.saturating_sub(span));
    let from = from_ms.map_or_else(String::new, iso_string);
    let transcripts = asked.transcripts(ctx, from_ms).map_err(Stop::message)?;
    let (limit, until) = (asked.limit.unwrap_or(DEFAULT_LIMIT), deadline(&ctx.env));
    let mut told = Told::default();
    for (read, transcript) in transcripts.iter().enumerate() {
        match told.read(&asked, transcript, &from, json, limit, until) {
            Ok(true) => {}
            Ok(false) => {
                told.stopped = Some(read);
                break;
            }
            Err(why) => told.faults.push(format!("{} was not read to its end: {why}", transcript.path)),
        }
    }
    let mut notes = std::mem::take(&mut told.faults);
    if let Some(read) = told.stopped {
        let limit = seconds(budget_ms(&ctx.env));
        notes.push(format!("STOPPED at the {limit} limit after {read} of {} transcripts: what is below is partial; name a session, --project or a shorter --since", transcripts.len()));
    }
    if told.unread > 0 {
        notes.push(format!("{} line(s) are no record and were left out", told.unread));
    }
    let since = if from.is_empty() { String::new() } else { format!(" since {from}") };
    let of = format!("{} record(s) of {} transcript(s){since}; times in UTC", told.matching, transcripts.len());
    if let Some(by) = asked.by {
        let counted = told.counted(by, limit, json);
        return Ok((if json { counted } else { format!("{counted}{of}\n") }, notes));
    }
    told.lines.sort_by(|a, b| a.0.cmp(&b.0));
    let shown = if limit == 0 { &told.lines[..] } else { &told.lines[told.lines.len().saturating_sub(limit)..] };
    let lines: String = shown.iter().map(|(_, line)| format!("{line}\n")).collect();
    if json {
        return Ok((lines, notes));
    }
    let newest = if shown.len() < told.matching { format!("the newest {} of ", shown.len()) } else { String::new() };
    Ok((format!("{lines}{newest}{of}\n"), notes))
}
