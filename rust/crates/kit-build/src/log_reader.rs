//! `builds --log [<project>] [--since 2h] [--failed]`: who waited for which build, how each build and edit went, and the
//! totals. A project is named by its folder, or by its path; what lies inside it counts to it.

use kit_base::Env;
use kit_broker::slots::build_log::log_dir;
use kit_broker::slots::iso_time::iso_string;

use crate::entry::EXIT_REFUSED;
use crate::log_entries::{Entries, Entry};
use crate::log_text::{date_and_clock, line, totals, went_wrong, who};
use crate::machine::now_ms;

pub const USAGE: &str = "usage: builds --log [<project>] [--since 2h] [--failed]
  <project>  its folder name, or its path
  --since    how far back: a number with s, m, h or d (24h when not given)
  --failed   only what failed, was refused or has no end recorded; the totals still count everything";
const EXIT_NOT_READ: i32 = 1;
const DEFAULT_SINCE: &str = "24h";
/// Lines nobody can read that are named one by one.
const MOST_NAMED: usize = 5;

#[derive(Default)]
struct Asked {
    project: Option<String>,
    since_ms: i64,
    failed: bool,
}

fn span_ms(text: &str) -> Option<i64> {
    let unit = match text.chars().last()? {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return None,
    };
    let count: i64 = text[..text.len() - 1].parse().ok().filter(|count| *count > 0)?;
    count.checked_mul(unit * 1000)
}

fn asked(args: &[String]) -> Option<Asked> {
    let mut asked = Asked { since_ms: span_ms(DEFAULT_SINCE)?, ..Asked::default() };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--failed" {
            asked.failed = true;
        } else if arg == "--since" {
            asked.since_ms = span_ms(args.next()?)?;
        } else if let Some(span) = arg.strip_prefix("--since=") {
            asked.since_ms = span_ms(span)?;
        } else if arg.starts_with('-') || asked.project.is_some() {
            return None;
        } else {
            asked.project = Some(arg.clone());
        }
    }
    Some(asked)
}

fn comparable(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Whether `entry` is of the project `name`: a folder of that name lies on its path, or its path begins with `name`.
fn is_of(entry: &Entry, name: &str) -> bool {
    let name = comparable(name);
    let places = ["tree", "cwd"].map(|key| comparable(entry.text(key)));
    if name.contains('/') {
        return places.iter().any(|place| *place == name || place.starts_with(&format!("{name}/")));
    }
    comparable(entry.text("project")) == name || places.iter().any(|place| place.split('/').any(|folder| folder == name))
}

fn report(asked: &Asked, dir: &str, entries: &Entries, since_ms: i64) -> String {
    let leader = |id: &str| entries.all.iter().find(|entry| entry.text("id") == id).map(who);
    let chosen: Vec<&Entry> = entries.all.iter().filter(|entry| asked.project.as_ref().is_none_or(|name| is_of(entry, name))).collect();
    let shown: Vec<&Entry> = chosen.iter().copied().filter(|entry| !asked.failed || went_wrong(entry)).collect();
    let of = asked.project.as_ref().map_or_else(String::new, |name| format!(" of {name}"));
    let mut said = vec![format!("Build log{of} since {}, times in UTC, from {dir}", iso_string(since_ms))];
    let mut date = String::new();
    for entry in &shown {
        let (day, _) = date_and_clock(entry.at_ms);
        if day != date {
            said.push(day.clone());
            date = day;
        }
        said.push(line(entry, leader));
    }
    if shown.is_empty() {
        said.push(if chosen.is_empty() { "nothing recorded" } else { "nothing failed" }.to_string());
    }
    said.push("Totals".to_string());
    said.extend(totals(&chosen).into_iter().map(|total| format!("  {total}")));
    let unread = &entries.unread;
    said.push(format!("  {} line{} could not be read", unread.len(), if unread.len() == 1 { "" } else { "s" }));
    said.extend(unread.iter().take(MOST_NAMED).map(|one| format!("    {} line {}: {}", one.file, one.line, one.why)));
    said.join("\n")
}

/// The text of the call, or what it says on standard error and the code it ends with.
pub fn answer(args: &[String], env: &Env) -> Result<String, (i32, String)> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(USAGE.to_string());
    }
    let asked = asked(args).ok_or_else(|| (EXIT_REFUSED, USAGE.to_string()))?;
    let since_ms = now_ms().saturating_sub(asked.since_ms);
    let read = log_dir(env).and_then(|dir| Entries::read(&dir, since_ms).map(|entries| (entries, dir.clone())).map_err(|error| format!("{dir}: {error}")));
    let (entries, dir) = read.map_err(|error| (EXIT_NOT_READ, format!("the build log cannot be read: {error}")))?;
    Ok(report(&asked, &dir, &entries, since_ms))
}

pub fn main(args: &[String], env: &Env) -> i32 {
    match answer(args, env) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err((code, said)) => {
            eprintln!("{said}");
            code
        }
    }
}
