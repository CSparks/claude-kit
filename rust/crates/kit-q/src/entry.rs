//! `kit-q <verb> [arguments] [--json] [--root <store root>]`: answers one search and ends. A verb it does not answer goes to
//! `scripts/q.mjs` of the same kit folder with the same arguments.

use std::rc::Rc;

use kit_base::excluded_trees::{excluded_roots, refusal};
use kit_base::local_path::LocalPath;
use kit_service_link::front::Front;
use kit_store::command::{self, FAILED, MISUSED};
use kit_store::unbounded::resolve_store_root;
use serde_json::{json, Value};

use crate::answer::{registry_rows, Call};
use crate::code_root::code_root;
use crate::ctx::Ctx;
use crate::gates::{dry_run, gates};
use crate::index::{Indexes, Source};
use crate::show::{shown, Shown};
use crate::fts::Found;
use crate::work::{self, help, How};
use crate::{fts, gap_hints, lines, records, registry, row, rules, unserved, value, Stop};

/// The verbs this program answers beside those about work items. The JavaScript has no `records`, no `rules` and no `value`.
pub const ANSWERED: &[&str] = &["code", "sym", "file", "lines", "value", "show", "gates", "rules", "fts", "records"];
/// The option that stands for the verb `topic`, whatever verb is named.
const TOPIC: &str = "--topic";
/// The options these verbs take; any other is filed as a gap by the JavaScript.
const LINES_OPTIONS: [&str; 5] = ["--rev", "--range", "--count", "--limit", "--clean-room"];
const SHOW_OPTIONS: [&str; 2] = ["--project", "--scope"];

/// A command line without the options every verb takes.
struct Line {
    json: bool,
    /// The files are read in place of the database, which the JavaScript does.
    no_db: bool,
    /// The folder `--root` names, as it was given; [`Place::of`] judges it.
    root: Option<String>,
    rest: Vec<String>,
}

/// The folders one call starts from.
struct Place {
    /// The one `--root` names.
    forced: Option<LocalPath>,
    /// That one, or the caller's project.
    store_root: LocalPath,
}

impl Place {
    /// The error says which folder is not on a local drive, by its own path or by a link.
    fn of(ctx: &Ctx, root: Option<&str>) -> Result<Place, String> {
        let forced = root.map(|root| ctx.local(".", root).map_err(|why| format!("--root {why}"))).transpose()?;
        let near = || ctx.local(".", &resolve_store_root(&ctx.cwd, &ctx.env).unwrap_or_default());
        let store_root = forced.clone().map_or_else(near, Ok)?;
        // The store may be a link itself.
        if !store_root.join(".ai").is_some_and(|store| store.stays_local()) {
            return Err(format!("'{store_root}' is not on a local drive: a link on its way leads elsewhere"));
        }
        Ok(Place { forced, store_root })
    }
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
pub(crate) fn is_long_option(arg: &str) -> bool {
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

fn search_store(ctx: &Ctx, line: &Line, args: &[String], place: &Place) -> Result<Answer, Stop> {
    if let Some(unknown) = args.iter().find(|arg| is_long_option(arg) && !fts::OPTIONS.contains(&arg.as_str())) {
        // An option this search lacks is filed as a gap, which the JavaScript does.
        let hint = gap_hints::hint("fts", unknown).ok_or(Stop::HandOver)?;
        return Err(Stop::message(format!("'fts' does not take {unknown}. {hint}")));
    }
    if line.no_db {
        return Err(Stop::HandOver);
    }
    fts::fts(ctx, args, &place.store_root, place.forced.as_ref(), line.json).map(Answer::Found)
}

fn answer(ctx: &Rc<Ctx>, line: &Line, place: &Place, now_ms: i64) -> Result<Answer, Stop> {
    let (root, forced) = (&place.store_root, place.forced.as_ref());
    let about_items = |verb: &str, args: &[String]| {
        let how = How { json: line.json, no_db: line.no_db, forced_root: forced, now_ms };
        work::answer(ctx, verb, args, root, &how).map(Answer::Judged)
    };
    if let Some(at) = line.rest.iter().position(|arg| arg == TOPIC) {
        return about_items("topic", line.rest.get(at + 1).map(std::slice::from_ref).unwrap_or_default());
    }
    let Some((verb, args)) = line.rest.split_first() else {
        return Ok(Answer::Judged(command::Answer { stderr: help::SURFACE.to_string(), code: MISUSED, ..command::Answer::default() }));
    };
    if ["--help", "-h", "help"].contains(&verb.as_str()) {
        return Ok(Answer::Text(help::SURFACE.to_string()));
    }
    if args.iter().any(|arg| arg == "--help") {
        return Ok(Answer::Text(help::of(verb)));
    }
    if work::is_verb(verb) {
        return about_items(verb, args);
    }
    if !ANSWERED.contains(&verb.as_str()) {
        return Err(Stop::HandOver);
    }
    let lacks = |options: &[&str]| args.iter().any(|arg| is_long_option(arg) && !options.contains(&arg.as_str()));
    match verb.as_str() {
        "lines" if lacks(&LINES_OPTIONS) => return Err(Stop::HandOver),
        "show" if lacks(&SHOW_OPTIONS) => return Err(Stop::HandOver),
        "lines" => return Ok(Answer::Rows(lines::rows(ctx, args))),
        "value" => return Ok(Answer::Rows(value::rows(ctx, args))),
        "show" => return shown(ctx, args, root).map(Answer::Items),
        "gates" => {
            let judged = dry_run(ctx, args, root, forced)?;
            return judged.map_or_else(|| gates(ctx, args, root).map(Answer::Text), |answer| Ok(Answer::Judged(answer)));
        }
        "rules" => return rules::rules(ctx, args, root).map(Answer::Text),
        "fts" => return search_store(ctx, line, args, place),
        "records" => return records::records(ctx, args, line.json, now_ms).map(|(text, notes)| Answer::Found(Found { text, notes })),
        _ => {}
    }
    if let (Some(spec), rest) = registry::take(args) {
        return registry_rows(ctx, verb, &spec, &rest, root.as_str()).map(Answer::Rows);
    }
    let root = code_root(ctx, &ctx.cwd, forced);
    Call { ctx, indexes: Indexes::default(), verb, args, root: &root, source: Source::Repo, caller_root: None }.rows().map(Answer::Rows)
}

/// Answers one command line, or `None` when `scripts/q.mjs` has to; nothing is written then.
pub fn run(call: &command::Call) -> Option<command::Answer> {
    let ctx = Rc::new(Ctx::new(call.env.clone(), call.cwd.clone(), call.kit_root.clone()));
    let said = |code: i32, stderr: String| command::Answer { stderr, code, ..command::Answer::default() };
    let excluded = excluded_roots(&json!({ "excluded": Value::Array(ctx.registry.excluded.clone()) }));
    if let Some(refused) = refusal("q", &ctx.cwd, &excluded) {
        return Some(said(MISUSED, refused));
    }
    let line = read(&call.args);
    let place = match Place::of(&ctx, line.root.as_deref()) {
        Ok(place) => place,
        Err(why) => return Some(said(FAILED, format!("q: {why}\n"))),
    };
    let printed = |stdout: String| command::Answer { stdout, ..command::Answer::default() };
    let mut answer = match answer(&ctx, &line, &place, call.now_ms) {
        Ok(Answer::Rows(rows)) => printed(row::printed(&rows, line.json)),
        Ok(Answer::Items(Shown { lines, fault })) => {
            let printed = printed(row::printed_lines(&lines, line.json));
            fault.map_or(printed.clone(), |fault| command::Answer { stderr: format!("{fault}\n"), code: FAILED, ..printed })
        }
        Ok(Answer::Text(text)) => printed(text),
        Ok(Answer::Found(Found { text, notes })) => {
            command::Answer { stderr: notes.iter().map(|note| format!("{note}\n")).collect(), ..printed(text) }
        }
        Ok(Answer::Judged(judged)) => judged,
        Err(Stop::Refused(text)) => said(FAILED, format!("{text}\n")),
        Err(Stop::Message(text)) => said(FAILED, format!("q: {text}\n")),
        Err(Stop::HandOver) => return None,
    };
    if let Some(notice) = unserved::notice(&ctx.env) {
        answer.stderr.insert_str(0, &format!("{notice}\n"));
    }
    Some(answer)
}

pub fn main(args: Vec<String>) -> i32 {
    Front { name: "q", run, tells: false }.main(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::Env;

    const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

    #[test]
    fn a_folder_named_by_root_starts_at_the_callers_folder() {
        let dir = TempDir::new("q-root");
        dir.write("shop/.ai/config.yml", "ids:\n  key: \"SHP\"\n");
        dir.write("shop/.ai/tickets/SHP-T001-a.md", "---\nid: SHP-T001\ntitle: \"The till\"\nstatus: todo\n---\n\n# SHP-T001\n");
        dir.write("registry.json", "{}\n");
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", dir.path("registry.json").as_str()), ("CLAUDE_HOME", &dir.path("home")), ("CLAUDE_KIT_DB", &dir.path("kit.db"))]);
        let ask = |cwd: String, root: &str| {
            let args = ["show", "SHP-T001", "--root", root].map(str::to_string).to_vec();
            run(&command::Call::new(args, cwd, env.clone(), KIT.to_string(), 0)).unwrap()
        };
        let whole = ask(dir.path("."), &dir.path("shop"));
        assert!(whole.code == 0 && whole.stdout.contains("The till"), "{whole:?}");
        assert_eq!(ask(dir.path("."), "shop"), whole);
        assert!(!ask(dir.path("home"), "shop").stdout.contains("The till"));
    }

    #[test]
    fn a_folder_on_another_machine_is_never_opened() {
        let dir = TempDir::new("q-far");
        dir.write("registry.json", "{}\n");
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", dir.path("registry.json").as_str()), ("CLAUDE_HOME", &dir.path("home")), ("CLAUDE_KIT_DB", &dir.path("kit.db"))]);
        let ask = |words: &[&str]| run(&command::Call::new(words.iter().map(|word| (*word).to_string()).collect(), dir.path("."), env.clone(), KIT.to_string(), 0)).unwrap();
        for far in ["//host", r"\\host", "//host/", r"\??\UNC\host\share", "//host/share/a.rs", r"\\host\share\a.rs", r"\\?\UNC\host\share\a.rs"] {
            for words in [
                &["open", "--root", far][..],
                &["drift", "--root", far],
                &["verify", "--root", far],
                &["code", "x", "--root", far],
                &["code", "x", "--dir", far],
                &["sym", "x", "--dir", far],
                &["file", "x", "--dir", far],
                &["code", "x", "--repo", far],
                &["code", "x", "--path", far],
                &["code", "x", "--path", "src", "--path", far],
                &["code", "x", "--dir", ".", "--path", far],
                &["code", "x", "--clean-room", "--path", far],
                &["code", "x", "--clean-room", "--rev", "HEAD", "--path", far],
                &["lines", far],
                &["lines", far, "--rev", "HEAD"],
                &["lines", far, "--clean-room"],
                &["value", far, "."],
                &["value", far, ".", "--clean-room"],
                &["gates", "reply", "--draft", far],
                &["gates", "question", "--draft", far],
                &["gates", "agent", "--draft", far],
                &["gates", "reply", "--draft", "a.txt", "--transcript", far],
            ] {
                let told = ask(words);
                let said = told.stderr.clone() + &told.stdout;
                assert!(said.contains("is not on a local drive"), "{words:?}: {told:?}");
            }
        }
        for sql in ["PRAGMA temp_store_directory = '//host/share'", "EXPLAIN QUERY PLAN PRAGMA temp_store_directory = '//host/share'", "SELECT 1; ATTACH '//host/share' AS far"] {
            let told = ask(&["sql", sql]);
            assert!(told.code == FAILED && told.stdout.is_empty(), "{sql}: {told:?}");
        }
    }

    #[cfg(windows)]
    fn link(target: &str, at: &str) -> bool {
        std::os::windows::fs::symlink_dir(target, at).is_ok()
    }

    #[cfg(unix)]
    fn link(target: &str, at: &str) -> bool {
        std::os::unix::fs::symlink(target, at).is_ok()
    }

    #[test]
    fn a_link_that_leads_to_another_machine_is_not_followed() {
        const FAR: &str = "//kit-no-such-host.invalid/share";
        let dir = TempDir::new("q-link");
        dir.write("registry.json", "{}\n");
        dir.write("shop/.ai/config.yml", "ids:\n  key: \"SHP\"\n");
        dir.write("shop/.ai/tickets/SHP-T001-a.md", "---\nid: SHP-T001\ntitle: \"The till\"\nstatus: todo\n---\n\n# SHP-T001\n");
        dir.write("shop/src/a.rs", "fn till() {}\n");
        dir.write("bare/a.txt", "x\n");
        if !link(FAR, &dir.path("far")) {
            println!("this user may make no link");
            return;
        }
        assert!(link(FAR, &dir.path("shop/src/far")) && link(FAR, &dir.path("shop/.ai/decisions")) && link(FAR, &dir.path("bare/.ai")));
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", dir.path("registry.json").as_str()), ("CLAUDE_HOME", &dir.path("home")), ("CLAUDE_KIT_DB", &dir.path("kit.db"))]);
        let ask = |words: &[&str]| run(&command::Call::new(words.iter().map(|word| (*word).to_string()).collect(), dir.path("."), env.clone(), KIT.to_string(), 0)).unwrap();
        for root in ["far", "far/below", "bare"] {
            for verb in ["open", "show", "governing", "code"] {
                let told = ask(&[verb, "x", "--root", root]);
                assert!(told.code == FAILED && told.stderr.contains("a link on its way leads elsewhere"), "{verb} {root}: {told:?}");
            }
        }
        assert!(ask(&["show", "SHP-T001", "--root", "shop"]).stdout.contains("The till"));
        let found = ask(&["code", "till", "--dir", "shop/src"]);
        assert!(found.stdout.contains("a.rs"), "{found:?}");
        for words in [&["lines", "far/a.rs"][..], &["lines", "shop/src/far/a.rs", "--rev", "HEAD"], &["code", "x", "--dir", "far"], &["code", "x", "--path", "shop/src/far/a"]] {
            let told = ask(words);
            assert!(!told.stdout.contains("fn "), "{words:?}: {told:?}");
        }
    }

    #[test]
    fn the_general_options_are_taken_from_anywhere() {
        let args: Vec<String> = "code --json x --root D:/a y --no-db".split(' ').map(str::to_string).collect();
        let line = read(&args);
        assert_eq!((line.json, line.root.as_deref(), line.rest.join(" ")), (true, Some("D:/a"), "code x y".to_string()));
    }
}
