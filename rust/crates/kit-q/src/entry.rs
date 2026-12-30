//! `kit-q <verb> [arguments] [--json] [--root <store root>]`: answers one search and ends. A verb it does not answer goes to
//! `scripts/q.mjs` of the same kit folder with the same arguments.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use kit_base::excluded_trees::{excluded_roots, refusal};
use kit_base::Env;
use kit_store::command;
use kit_store::unbounded::resolve_store_root;
use serde_json::{json, Value};

use crate::answer::{registry_rows, script, Call};
use crate::code_root::code_root;
use crate::ctx::{exists, join, Ctx};
use crate::gates::{dry_run, gates};
use crate::index::{Indexes, Source};
use crate::show::{shown, Shown};
use crate::fts::Found;
use crate::{fts, gap_hints, lines, registry, row, unserved, Stop};

/// The verbs this program answers.
pub const ANSWERED: &[&str] = &["code", "sym", "file", "lines", "show", "gates", "fts"];
const SCRIPT: &str = "q.mjs";
const EXIT_FAILED: i32 = 1;
const EXIT_REFUSED: i32 = 2;
/// The options these verbs take; any other is filed as a gap by the JavaScript.
const LINES_OPTIONS: [&str; 6] = ["--rev", "--range", "--count", "--limit", "--clean-room", "--topic"];
const SHOW_OPTIONS: [&str; 2] = ["--project", "--scope"];

/// The nearest folder above this program that holds the kit's scripts.
fn kit_root() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    let holds = |dir: &&Path| exists(&join(&[&dir.to_string_lossy(), "scripts", SCRIPT]));
    program.ancestors().skip(1).find(holds).map_or_else(String::new, |dir| dir.to_string_lossy().into_owned())
}

/// A command line without the options every verb takes.
struct Line {
    json: bool,
    /// The files are read in place of the database, which the JavaScript does.
    no_db: bool,
    root: Option<String>,
    rest: Vec<String>,
}

fn read(args: &[String]) -> Line {
    let follows_root = |at: usize| at > 0 && args[at - 1] == "--root";
    let is_general = |at: usize, arg: &str| matches!(arg, "--json" | "--no-db" | "--root") || follows_root(at);
    Line {
        json: args.iter().any(|arg| arg == "--json"),
        no_db: args.iter().any(|arg| arg == "--no-db"),
        root: args.iter().position(|arg| arg == "--root").and_then(|at| args.get(at + 1)).filter(|root| !root.is_empty()).cloned(),
        rest: args.iter().enumerate().filter(|(at, arg)| !is_general(*at, arg)).map(|(_, arg)| arg.clone()).collect(),
    }
}

/// An option in the shape `--name`, all lower case.
fn is_long_option(arg: &str) -> bool {
    arg.strip_prefix("--").is_some_and(|name| name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
}

/// What a call prints.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Rows(Vec<row::Row>),
    Items(Shown),
    Text(String),
    Found(Found),
    Judged(command::Answer),
}

fn search_store(ctx: &Ctx, line: &Line, args: &[String], root: &str) -> Result<Answer, Stop> {
    if let Some(unknown) = args.iter().find(|arg| is_long_option(arg) && !fts::OPTIONS.contains(&arg.as_str())) {
        // An option this search lacks is filed as a gap, which the JavaScript does.
        let hint = gap_hints::hint("fts", unknown).ok_or(Stop::HandOver)?;
        return Err(Stop::message(format!("'fts' does not take {unknown}. {hint}")));
    }
    if line.no_db {
        return Err(Stop::HandOver);
    }
    fts::fts(ctx, args, root, line.root.as_deref(), line.json).map(Answer::Found)
}

fn answer(ctx: &Rc<Ctx>, line: &Line) -> Result<Answer, Stop> {
    let Some((verb, args)) = line.rest.split_first() else { return Err(Stop::HandOver) };
    let asks_for_help = args.iter().any(|arg| arg == "--help");
    if !ANSWERED.contains(&verb.as_str()) || asks_for_help || line.rest.iter().any(|arg| arg == "--topic") {
        return Err(Stop::HandOver);
    }
    let lacks = |options: &[&str]| args.iter().any(|arg| is_long_option(arg) && !options.contains(&arg.as_str()));
    let store_root = || line.root.clone().or_else(|| resolve_store_root(&ctx.cwd, &ctx.env)).unwrap_or_else(|| ctx.cwd.clone());
    match verb.as_str() {
        "lines" if lacks(&LINES_OPTIONS) => return Err(Stop::HandOver),
        "show" if lacks(&SHOW_OPTIONS) => return Err(Stop::HandOver),
        "lines" => return Ok(Answer::Rows(lines::rows(ctx, args))),
        "show" => return shown(ctx, args, &store_root()).map(Answer::Items),
        "gates" => {
            let judged = dry_run(ctx, args, &store_root(), line.root.as_deref())?;
            return judged.map_or_else(|| gates(ctx, args, &store_root()).map(Answer::Text), |answer| Ok(Answer::Judged(answer)));
        }
        "fts" => return search_store(ctx, line, args, &store_root()),
        _ => {}
    }
    if let (Some(spec), rest) = registry::take(args) {
        return registry_rows(ctx, verb, &spec, &rest, &store_root()).map(Answer::Rows);
    }
    let root = code_root(ctx, &ctx.cwd, line.root.as_deref());
    Call { ctx, indexes: Indexes::default(), verb, args, root: &root, source: Source::Repo, caller_root: None }.rows().map(Answer::Rows)
}

/// Runs the JavaScript on the same arguments, on this program's own streams.
fn hand_over(ctx: &Ctx, args: &[String]) -> i32 {
    let started = Command::new("node").arg(script(ctx, SCRIPT)).args(args).status();
    match started {
        Ok(status) => status.code().unwrap_or(EXIT_FAILED),
        Err(error) => {
            eprintln!("q: node did not start for a query this program does not answer: {error}");
            EXIT_FAILED
        }
    }
}

/// Writes the answer; a reader that closed early has all it wanted.
fn print(text: &str) -> i32 {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => EXIT_FAILED,
        _ => 0,
    }
}

pub fn main(args: Vec<String>) -> i32 {
    let cwd = std::env::current_dir().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
    let ctx = Rc::new(Ctx::new(Env::from_process(), cwd, kit_root()));
    let excluded = excluded_roots(&json!({ "excluded": Value::Array(ctx.registry.excluded.clone()) }));
    if let Some(refused) = refusal("q", &ctx.cwd, &excluded) {
        eprint!("{refused}");
        return EXIT_REFUSED;
    }
    let line = read(&args);
    let answered = answer(&ctx, &line);
    if answered == Err(Stop::HandOver) {
        return hand_over(&ctx, &args);
    }
    if let Some(notice) = unserved::notice(&ctx.env) {
        eprintln!("{notice}");
    }
    match answered {
        Ok(Answer::Rows(rows)) => print(&row::printed(&rows, line.json)),
        Ok(Answer::Items(Shown { lines, fault })) => {
            let printed = print(&row::printed_lines(&lines, line.json));
            fault.map_or(printed, |fault| {
                eprintln!("{fault}");
                EXIT_FAILED
            })
        }
        Ok(Answer::Text(text)) => print(&text),
        Ok(Answer::Found(Found { text, notes })) => {
            notes.iter().for_each(|note| eprintln!("{note}"));
            print(&text)
        }
        Ok(Answer::Judged(command::Answer { stdout, stderr, code })) => {
            eprint!("{stderr}");
            print(&stdout).max(code)
        }
        Err(Stop::Refused(text)) => {
            eprintln!("{text}");
            EXIT_FAILED
        }
        Err(Stop::Message(text)) => {
            eprintln!("q: {text}");
            EXIT_FAILED
        }
        Err(Stop::HandOver) => EXIT_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_general_options_are_taken_from_anywhere() {
        let args: Vec<String> = "code --json x --root D:/a y --no-db".split(' ').map(str::to_string).collect();
        let line = read(&args);
        assert_eq!((line.json, line.root.as_deref(), line.rest.join(" ")), (true, Some("D:/a"), "code x y".to_string()));
    }
}
