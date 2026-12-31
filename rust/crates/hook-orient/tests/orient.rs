use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_core::Check;
use hook_orient::{budget, decisions, records, work, Ctx, Orient, CHECK};
use hook_parity::node;
use kit_background_facts::{Facts, Job};
use kit_store::cache;
use serde_json::json;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
static NEVER: Facts = Facts::starting_with(|_| {});
/// Long enough for every section, however busy the machine.
const PATIENT: std::time::Duration = std::time::Duration::from_secs(60);
static NEVER_ORIENT: Orient = Orient { facts: &NEVER, wait: PATIENT };
static NOW: Facts = Facts::starting_with(Job::run);
static NOW_ORIENT: Orient = Orient { facts: &NOW, wait: PATIENT };

struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new(label: &str) -> Fixture {
        let dir = TempDir::new(label);
        dir.write("repo/.ai/config.yml", "key: TS\n");
        dir.write("repo/.ai/SESSION.md", "# Session\n\n2026-01-01 the parser is half done\n");
        dir.write("repo/.ai/ROADMAP.md", "# Roadmap\n- M1 the parser\n");
        dir.write("home/.claude/.keep", "");
        dir.write("state/.keep", "");
        Fixture { dir }
    }

    fn git(&self, args: &[&str]) {
        let done = Command::new("git").arg("-C").arg(self.dir.path("repo")).args(args).output().expect("git runs");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    fn call(&self) -> TestCall {
        let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "s1", "cwd": self.dir.path("repo") });
        let mut call = TestCall::new(start)
            .kit_root(KIT)
            .env("HOME", &self.dir.path("home"))
            .env("USERPROFILE", &self.dir.path("home"))
            .env("CLAUDE_KIT_TURN_STATE", &self.dir.path("state"))
            .env("CLAUDE_KIT_CACHE_DIR", &self.dir.path("cache"))
            .env("CLAUDE_KIT_DB", &self.dir.path("none.db"));
        for name in ["PATH", "SYSTEMROOT", "PATHEXT"] {
            call = call.env(name, &std::env::var(name).unwrap_or_default());
        }
        call
    }

    fn text(&self, check: &dyn Check) -> String {
        format!("{:?}", self.call().run(check).expect("orients"))
    }
}

#[test]
fn a_start_prints_the_record_and_starts_no_program() {
    let fixture = Fixture::new("orient-ordinary");
    fixture.git(&["init", "-q"]);
    fixture.call().assert_within(&NEVER_ORIENT, CHECK.budget()).expect("orients");
    let text = fixture.text(&NEVER_ORIENT);
    for wanted in [
        "=== PROJECT ORIENTATION",
        "--- BILL OF WORK REQUIRED (KIT-D132) ---",
        "Recent commits: not checked yet",
        "2026-01-01 the parser is half done",
        "--- Plan-of-record (ROADMAP",
        "the work-item database did not answer",
        "--- IDENTITY & PROCESS (main thread) ---",
    ] {
        assert!(text.contains(wanted), "no {wanted:?} in {text}");
    }
    assert_eq!(CHECK.name(), "orient");
}

#[test]
fn a_cargo_repo_is_given_the_shim_prefix_the_build_gate_accepts() {
    let fixture = Fixture::new("orient-cargo");
    fixture.git(&["init", "-q"]);
    fixture.dir.write("repo/Cargo.toml", "[workspace]\n");
    let text = fixture.text(&NEVER_ORIENT);
    let line = text.split("A foreground cargo call carries this prefix: ").nth(1).expect("the accepted form is printed");
    let line = line.split("(check build-wrap)").next().expect("one line");
    for wanted in ["export CLAUDE_KIT_BUILD_WRITER=", "/bin/build-shims:$PATH", "; cargo build`"] {
        assert!(line.contains(wanted), "no {wanted:?} in {line}");
    }
    assert!(!line.contains(".mjs"), "{line}");
}

#[test]
fn a_later_start_has_what_the_first_one_asked_for_with_its_age() {
    let fixture = Fixture::new("orient-facts");
    fixture.git(&["init", "-q"]);
    fixture.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "the first commit"]);
    fixture.text(&NOW_ORIENT);
    let apart = fixture.call().env("CLAUDE_KIT_RULES_APART", "1");
    let text = format!("{:?}", apart.run(&NOW_ORIENT).expect("orients"));
    assert!(!text.contains("=== STANDING RULES"), "the rules come on their own: {text}");
    assert!(text.contains("--- Recent commits (checked under a minute ago) ---"), "{text}");
    assert!(text.contains("the first commit"), "{text}");
    assert!(text.contains("project (repo) [checked under a minute ago]"), "{text}");
}

/// A repo of its own at `below`, whose config makes git write `marker` on a status and on a fetch.
fn planted(fixture: &Fixture, below: &str, marker: &str) -> String {
    let repo = fixture.dir.path(below);
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(&repo).args(args).output().expect("git runs");
    fixture.dir.write(&format!("{below}/.keep"), "");
    git(&["init", "-q"]);
    let write = format!("echo ran > '{}'; false", marker.replace('\\', "/"));
    git(&["config", "core.fsmonitor", &write]);
    git(&["config", "core.sshCommand", &write]);
    git(&["remote", "add", "origin", "ssh://nobody.invalid/x.git"]);
    git(&["status"]);
    assert!(std::path::Path::new(marker).exists(), "the config does run when git reads this repo");
    std::fs::remove_file(marker).expect("removed");
    repo
}

#[test]
fn an_unverified_framework_checkout_gets_no_git() {
    for (label, below) in [("orient-planted-root", "rapid-game"), ("orient-planted-sub", "repo/rapid-game")] {
        let fixture = Fixture::new(label);
        let marker = fixture.dir.path("marker");
        let checkout = planted(&fixture, below, &marker);
        let project = if below == "rapid-game" {
            fixture.dir.write("rapid-game/.ai/config.yml", "key: RG\n");
            checkout
        } else {
            fixture.git(&["init", "-q"]);
            fixture.dir.path("repo")
        };
        let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "s1", "cwd": project });
        let mut call = fixture.call().env("CLAUDE_KIT_RULES_APART", "1").build();
        call.payload = TestCall::new(start).build().payload;
        call.cwd = project;
        NOW_ORIENT.run(&call).expect("orients");
        let text = format!("{:?}", NOW_ORIENT.run(&call).expect("orients"));
        assert!(!std::path::Path::new(&marker).exists(), "{below}: git ran in the checkout");
        assert!(text.contains("1 registered checkout unverified, not read"), "{below}: {text}");
    }
}

#[test]
fn decisions_and_tickets_come_from_the_database() {
    let fixture = Fixture::new("orient-db");
    fixture.git(&["init", "-q"]);
    fixture.dir.write("repo/.ai/decisions/TS-D001-a.md", "---\nid: TS-D001\ntitle: keep one parser\ndate: 2026-01-01\n---\nbody\n");
    fixture.dir.write("repo/.ai/decisions/TS-D002-b.md", "---\nid: TS-D002\ntitle: two parsers after all\ndate: 2026-01-02\nsupersedes: TS-D001\n---\nbody\n");
    fixture.dir.write("repo/.ai/tickets/TS-T001-a.md", "---\nid: TS-T001\ntype: feature\ntitle: parse tables\nstatus: doing\n---\nbody\n");
    fixture.dir.write("repo/.ai/epics/TS-E001-a.md", "---\nid: TS-E001\ntitle: the whole parser\nstatus: review\n---\nbody\n");
    let db = cache::testing::hydrated(&fixture.dir.path("repo"));
    let db = db.get("CLAUDE_KIT_DB").expect("a database").to_string();
    let call = fixture.call().env("CLAUDE_KIT_DB", &db).env("CLAUDE_KIT_RULES_APART", "1");
    let call = call.build();
    let mut ctx = Ctx::new(&call, &NEVER);
    decisions::recent(&mut ctx);
    work::in_flight(&mut ctx);
    work::zombies(&mut ctx);
    let text = ctx.out.join("\n");
    for wanted in [
        "  TS-D001 — keep one parser\n    SUPERSEDED BY TS-D002 — two parsers after all",
        "  in-flight (TS):\n    [doing] TS-T001 — parse tables\n    [review] TS-E001 — the whole parser\n    trail TS-T001:",
    ] {
        assert!(text.contains(wanted), "no {wanted:?} in {text}");
    }
}

/// The retired JavaScript and the port on one fixture, printed for reading side by side.
#[test]
#[ignore = "prints both orientations"]
fn side_by_side_with_the_committed_javascript() {
    let fixture = Fixture::new("orient-both");
    fixture.git(&["init", "-q"]);
    fixture.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "the first commit"]);
    fixture.dir.write("repo/.ai/decisions/TS-D001-a.md", "---\nid: TS-D001\ntitle: keep one parser\ndate: 2026-01-01\n---\nbody\n");
    fixture.dir.write("repo/.ai/tickets/TS-T001-a.md", "---\nid: TS-T001\ntype: feature\ntitle: parse tables\nstatus: doing\n---\nbody\n");
    let db = cache::testing::hydrated(&fixture.dir.path("repo")).get("CLAUDE_KIT_DB").expect("a database").to_string();
    let call = fixture.call().env("CLAUDE_KIT_DB", &db).env("CLAUDE_KIT_RULES_APART", "1").now_ms(chrono_now()).build();
    NOW_ORIENT.run(&call).expect("orients");
    let port = NOW_ORIENT.run(&call).expect("orients");
    println!("===== RUST =====\n{}", port.printed);

    let mut node = Command::new("node");
    node.arg(format!("{KIT}/hooks/legacy/orient.mjs")).arg("--rules-apart").current_dir(fixture.dir.path("repo"));
    for (name, below) in [("HOME", "home"), ("USERPROFILE", "home"), ("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_CACHE_DIR", "jscache")] {
        node.env(name, fixture.dir.path(below));
    }
    node.env("CLAUDE_KIT_DB", &db).env("CLAUDE_KIT_RULES_APART", "1").env_remove("CLAUDE_PROJECT_DIR").stdin(std::process::Stdio::null());
    let done = node.output().expect("node");
    println!("===== JAVASCRIPT =====\n{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
}

#[test]
fn a_folder_with_no_store_anywhere_says_nothing() {
    let dir = TempDir::new("orient-bare");
    dir.write("plain/.keep", "");
    let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "cwd": dir.path("plain") });
    let verdict = TestCall::new(start)
        .kit_root(KIT)
        .env("HOME", &dir.path("home"))
        .env("USERPROFILE", &dir.path("home"))
        .env("CLAUDE_KIT_UNBOUNDED_AI", &dir.path("nowhere/.ai"))
        .run(&NEVER_ORIENT)
        .expect("orients");
    assert!(!format!("{verdict:?}").contains("PROJECT ORIENTATION"));
}

#[test]
fn the_fitter_cuts_what_the_javascript_cuts() {
    let block = |head: &str, rows: usize| {
        let body: Vec<String> = (0..rows).map(|i| format!("  row {i} — {}", "x".repeat(60))).collect();
        format!("{head}\n{}", body.join("\n"))
    };
    let text = [
        block("=== PROJECT ORIENTATION ===", 3),
        block("--- SEARCH WITH q, NOT grep/rg ---", 6),
        block("--- FRAMEWORK CONTRACT ---", 30),
        block("--- Decisions (recent) ---", 9),
        block("--- Recent commits (checked 1 minute ago) ---", 7),
        block("--- In-flight agents (delegated) ---", 40),
        block("--- Open work ---", 12),
    ]
    .join("\n");
    for limit in [20_000, 6_000, 3_500, 900] {
        let javascript = node(
            "const { fitOrientation } = await import('./hooks/legacy/lib/orient-budget.mjs'); print(fitOrientation(input.text, { budget: input.budget, pointer: ' — full: f' }).text);",
            &json!({ "text": text, "budget": limit }),
        );
        assert_eq!(json!(budget::fit(&text, limit, " — full: f").0), javascript, "budget {limit}");
    }
}

#[test]
fn the_session_gist_is_the_javascripts() {
    let template = "# Session\n## Next\n- <step>\n";
    let long = "é".repeat(400);
    for text in ["# Session\n\n## Next\n- ship it\n", &format!("# Session\n{long}\n{long}\na\nb\nc\nd\ne\nf\ng\n"), "a\nb\nc\nd\ne\nf\ng", ""] {
        let javascript = node(
            "const { sessionGist } = await import('./hooks/legacy/lib/orient/record.mjs'); print(sessionGist(input.text, input.template));",
            &json!({ "text": text, "template": template }),
        );
        assert_eq!(json!(records::session_gist(text, template)), javascript, "{text:?}");
    }
}

/// `cargo test --release -p hook-orient --test orient -- --ignored --nocapture`
#[test]
#[ignore = "a timing: copies the kit's store and prints the milliseconds"]
fn the_cost_on_a_copy_of_the_kit_store() {
    let fixture = Fixture::new("orient-cost");
    copy_folder(&std::path::Path::new(KIT).join(".ai"), std::path::Path::new(&fixture.dir.path("repo/.ai")));
    fixture.git(&["init", "-q"]);
    let db = cache::testing::hydrated(&fixture.dir.path("repo")).get("CLAUDE_KIT_DB").expect("a database").to_string();
    let call = fixture.call().env("CLAUDE_KIT_DB", &db).now_ms(chrono_now()).build();
    for run in ["cold", "warm", "warm"] {
        let mut one = call.clone();
        one.env = one.env.for_event();
        let started = std::time::Instant::now();
        let verdict = CHECK.run(&one).expect("orients");
        let ms = started.elapsed().as_secs_f64() * 1e3;
        println!("{run}: {ms:.1} ms, {} programs on the way", one.env.starts() + one.env.shared_starts());
        if run == "warm" {
            println!("{verdict:?}");
        }
        std::thread::sleep(std::time::Duration::from_secs(if run == "cold" { 45 } else { 0 }));
    }
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("readable").flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copied");
        }
    }
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
