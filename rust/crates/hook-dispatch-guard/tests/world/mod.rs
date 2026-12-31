//! The fixture both ways run on: a game on rapid-game with a store, a fresh capability table of its own and a database.

pub mod cases;

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use hook_core::testing::TestCall;
use hook_parity::{kit_root, run_rust, Outcome, Side};
use hook_dispatch_guard::CHECK;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;
use serde_json::{json, Value};

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("a clock").as_millis() as i64
}

pub fn iso_now() -> String {
    TestCall::new(json!({ "hook_event_name": "PreToolUse" })).now_ms(now_ms()).build().iso_now()
}

pub fn at(side: &Side, relative: &str) -> String {
    jspath::join(Style::native(), &[&side.dir, relative]).replace('\\', "/")
}

pub fn git_in(env: &Env, dir: &str, args: &[&str]) {
    let own = [&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"], args].concat();
    let done = Command::new("git").args(own).current_dir(dir).env_clear().envs(env.iter()).output().expect("git");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

fn ticket(id: &str, kind: &str, title: &str) -> String {
    format!("---\nid: {id}\ntype: {kind}\ntitle: {title}\nstatus: doing\n---\n\n## Description\n{title}\n")
}

/// The kit's capability table and lineup with every date set to `date`, as a ladder root of the fixture's own.
pub fn ladder(side: &Side, date: &str) {
    let table = std::fs::read_to_string(format!("{}/.ai/config.yml", kit_root())).expect("the kit's table");
    let dated = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}").expect("fixed").replace_all(&table, date);
    side.write("ladder/.ai/config.yml", &dated);
    side.write("ladder/.ai/model-lineup.json", &format!("{{\"refreshed\":\"{date}\",\"models\":[]}}\n"));
}

pub fn seed(side: &Side) {
    ladder(side, &iso_now()[..10]);
    side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    side.write("repo/.ai/tickets/KIT-T9001-second-track.md", &ticket("KIT-T9001", "feature", "Add another kind of track"));
    side.write("repo/.ai/tickets/KIT-T9002-lap-counter.md", &ticket("KIT-T9002", "bug", "The lap counter skips"));
    side.write(
        "repo/.ai/decisions/KIT-D010-replay-storage-model.md",
        "---\nid: KIT-D010\ntitle: Replays use one storage model, a file per replay\n---\n1. The storage of replays is one file per replay.\n",
    );
    side.write("repo/.ai/decisions/KIT-D011-database.md", "---\nid: KIT-D011\ntitle: Ghosts live in a database\nsupersedes: KIT-D009\n---\nText.\n");
    side.write("repo/.ai/inbox/2026-01-02-0900-note.md", "**Maintainer:** \"keep the track editor small and plain\"\n");
    side.write("repo/Cargo.toml", "[workspace]\n[workspace.dependencies]\nrg-meshkit = { path = \"rapid-game/rust/rg-meshkit\" }\n");
    side.write("repo/rapid-game/rust/rg-meshkit/Cargo.toml", "[package]\nname = \"rg-meshkit\"\n");
    side.write("repo/rapid-game/docs/CRATES.md", "| crate | purpose |\n|---|---|\n| rg-meshkit | meshes |\n");
    side.write("repo/rapid-game/docs/LESSONS.md", "### L-R01 meshes\nOne mesh per asset.\n");
    side.write("repo/.gitignore", "target/\n.ai/agents.jsonl\n.ai/queued-dispatch.jsonl\n");
    git_in(&side.env, &side.repo, &["add", "-A"]);
    git_in(&side.env, &side.repo, &["commit", "-qm", "seed"]);
}

/// A new fixture pair, `prepare` run on each side, both reading the fixture's table and a database of its items.
pub fn pair(prepare: &dyn Fn(&Side)) -> [Side; 2] {
    ["js", "rs"].map(|way| {
        let mut side = Side::new(way);
        let ladder_root = at(&side, "ladder");
        side.env.set("CLAUDE_KIT_LADDER_ROOT", &ladder_root);
        side.env.set("CLAUDE_KIT_NOW", "");
        seed(&side);
        prepare(&side);
        // Outside the fixture, so the database's own files are no difference.
        let database = kit_store::cache::testing::hydrated(&side.repo);
        for (name, value) in database.iter() {
            if name.eq_ignore_ascii_case("CLAUDE_KIT_DB") {
                side.env.set("CLAUDE_KIT_DB", value);
            }
        }
        side
    })
}

/// One run's text with what differs from fixture to fixture taken out.
fn plain(side: &Side, text: &str) -> String {
    let mut text = text.replace("\\\\", "/").replace('\\', "/");
    let dir = side.dir.replace('\\', "/");
    text = text.replace(&dir, "<fixture>");
    // The JavaScript still sends the copy of a built program into the build folder.
    text = text.replace("target/run/", "target/debug/").replace("out of the build folder", "beside itself");
    let draft = Regex::new(r"agent-[A-Za-z0-9_-]+\.json").expect("fixed");
    draft.replace_all(&text, "agent-<draft>.json").into_owned()
}

pub struct Run {
    pub javascript: Outcome,
    pub rust: Outcome,
}

/// Runs the call both ways, the fields of `extra` added to the payload.
pub fn run(sides: &[Side; 2], input: &dyn Fn(&Side) -> Value, extra: &dyn Fn(&Side) -> Value) -> Run {
    let payload = |side: &Side| {
        let mut payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Agent", "session_id": "parity", "cwd": side.repo, "tool_input": input(side) });
        if let (Some(payload), Some(extra)) = (payload.as_object_mut(), extra(side).as_object()) {
            payload.extend(extra.clone());
        }
        payload
    };
    let javascript = sides[0].run_js("dispatch-guard.mjs", &payload(&sides[0]));
    let rust = run_rust(CHECK, &payload(&sides[1]), &sides[1]);
    let clean = |side: &Side, o: Outcome| Outcome { status: o.status, stdout: plain(side, &o.stdout), stderr: plain(side, &o.stderr) };
    Run { javascript: clean(&sides[0], javascript), rust: clean(&sides[1], rust) }
}

/// The lines in no order: the port tells its warnings apart from the lines for the log, the JavaScript mixes the two.
fn unordered(outcome: &Outcome) -> String {
    let mut lines: Vec<&str> = outcome.stderr.split('\n').collect();
    lines.sort_unstable();
    lines.join("\n")
}

/// The first line the two differ in, with its neighbours.
pub fn difference(run: &Run) -> Option<String> {
    let (js, rust) = (&run.javascript, &run.rust);
    if js.status != rust.status {
        return Some(format!("status {} / {}\njs: {}\nrust: {}", js.status, rust.status, js.stderr, rust.stderr));
    }
    [("stdout", &js.stdout, &rust.stdout), ("stderr", &unordered(js), &unordered(rust))].into_iter().find_map(|(name, a, b)| {
        if a == b {
            return None;
        }
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
        let line = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)).unwrap_or(0);
        Some(format!("{name} line {}\n  js:   {:?}\n  rust: {:?}", line + 1, a.get(line), b.get(line)))
    })
}
