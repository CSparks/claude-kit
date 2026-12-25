use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Budget, Check};
use hook_orient::{budget, records, Orient, CHECK, NOT_CHECKED};
use hook_parity::node;
use kit_background_facts::{Facts, Job};
use serde_json::json;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
/// Every read of one start, and no program.
const WARM: Budget = Budget { ms: 500, starts: 0 };

static NEVER: Facts = Facts::starting_with(|_| {});
static NEVER_ORIENT: Orient = Orient { facts: &NEVER };
static NOW: Facts = Facts::starting_with(Job::run);
static NOW_ORIENT: Orient = Orient { facts: &NOW };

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
    fixture.call().assert_within(&NEVER_ORIENT, WARM).expect("orients");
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
    assert!(NOT_CHECKED.starts_with("!! "), "it is a block the fitter never cuts");
    assert_eq!(CHECK.name(), "orient");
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
            "const { fitOrientation } = await import('./hooks/lib/orient-budget.mjs'); print(fitOrientation(input.text, { budget: input.budget, pointer: ' — full: f' }).text);",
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
            "const { sessionGist } = await import('./hooks/lib/orient/record.mjs'); print(sessionGist(input.text, input.template));",
            &json!({ "text": text, "template": template }),
        );
        assert_eq!(json!(records::session_gist(text, template)), javascript, "{text:?}");
    }
}

/// `cargo test --release -p hook-orient --test orient -- --ignored --nocapture`
#[test]
#[ignore = "reads this machine's kit checkout"]
fn the_cost_on_this_checkout() {
    let root = std::fs::canonicalize(KIT).expect("the kit").to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "measure", "cwd": root });
    let mut call = TestCall::new(start).kit_root(&root).now_ms(chrono_now());
    for (name, value) in std::env::vars() {
        call = call.env(&name, &value);
    }
    let call = call.build();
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

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
