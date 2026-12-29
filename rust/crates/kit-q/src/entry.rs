//! `kit-q <verb> [arguments] [--json] [--root <store root>]`: answers one search and ends. A verb it does not answer goes to
//! `scripts/q.mjs` of the same kit folder with the same arguments.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use kit_base::excluded_trees::{excluded_roots, refusal};
use kit_base::Env;
use kit_store::unbounded::resolve_store_root;
use serde_json::{json, Value};

use crate::answer::{registry_rows, script, Call};
use crate::code_root::code_root;
use crate::ctx::{exists, join, Ctx};
use crate::index::{Indexes, Source};
use crate::{lines, registry, row, unserved, Rows, Stop};

/// The verbs this program answers.
pub const ANSWERED: [&str; 4] = ["code", "sym", "file", "lines"];
const SCRIPT: &str = "q.mjs";
const EXIT_FAILED: i32 = 1;
const EXIT_REFUSED: i32 = 2;
/// The options `q lines` takes; any other is filed as a gap by the JavaScript.
const LINES_OPTIONS: [&str; 6] = ["--rev", "--range", "--count", "--limit", "--clean-room", "--topic"];

/// The nearest folder above this program that holds the kit's scripts.
fn kit_root() -> String {
    let program = std::env::current_exe().unwrap_or_default();
    let holds = |dir: &&Path| exists(&join(&[&dir.to_string_lossy(), "scripts", SCRIPT]));
    program.ancestors().skip(1).find(holds).map_or_else(String::new, |dir| dir.to_string_lossy().into_owned())
}

/// A command line without the options every verb takes.
struct Line {
    json: bool,
    root: Option<String>,
    rest: Vec<String>,
}

fn read(args: &[String]) -> Line {
    let follows_root = |at: usize| at > 0 && args[at - 1] == "--root";
    let is_general = |at: usize, arg: &str| matches!(arg, "--json" | "--no-db" | "--root") || follows_root(at);
    Line {
        json: args.iter().any(|arg| arg == "--json"),
        root: args.iter().position(|arg| arg == "--root").and_then(|at| args.get(at + 1)).filter(|root| !root.is_empty()).cloned(),
        rest: args.iter().enumerate().filter(|(at, arg)| !is_general(*at, arg)).map(|(_, arg)| arg.clone()).collect(),
    }
}

/// An option in the shape `--name`, all lower case.
fn is_long_option(arg: &str) -> bool {
    arg.strip_prefix("--").is_some_and(|name| name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
}

fn answer(ctx: &Rc<Ctx>, line: &Line) -> Rows {
    let Some((verb, args)) = line.rest.split_first() else { return Err(Stop::HandOver) };
    let asks_for_help = args.iter().any(|arg| arg == "--help");
    if !ANSWERED.contains(&verb.as_str()) || asks_for_help || line.rest.iter().any(|arg| arg == "--topic") {
        return Err(Stop::HandOver);
    }
    if verb == "lines" {
        let lacks = |arg: &String| is_long_option(arg) && !LINES_OPTIONS.contains(&arg.as_str());
        return if args.iter().any(lacks) { Err(Stop::HandOver) } else { Ok(lines::rows(ctx, args)) };
    }
    if let (Some(spec), rest) = registry::take(args) {
        let root = line.root.clone().or_else(|| resolve_store_root(&ctx.cwd, &ctx.env)).unwrap_or_else(|| ctx.cwd.clone());
        return registry_rows(ctx, verb, &spec, &rest, &root);
    }
    let root = code_root(ctx, &ctx.cwd, line.root.as_deref());
    Call { ctx, indexes: Indexes::default(), verb, args, root: &root, source: Source::Repo, caller_root: None }.rows()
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
        Ok(rows) => print(&row::printed(&rows, line.json)),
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
