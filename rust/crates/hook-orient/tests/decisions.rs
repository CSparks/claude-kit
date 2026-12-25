//! The sections read from the items' frontmatter, against the JavaScript that opens every file for them. At most 9 programs
//! a test, one after another, each ended at its time limit.

use hook_core::testing::{TempDir, TestCall};
use hook_core::Call;
use hook_orient::{decision_facts, decisions, governs, kit_decisions, promotion, ruled, scopes, settled, signed, work, Ctx};
use hook_parity::node;
use kit_background_facts::Facts;
use kit_base::runner::{run_program, Program};
use kit_base::Env;
use kit_store::cache::{fronts, open_counts, Wanted};
use serde_json::{json, Value};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
static NEVER: Facts = Facts::starting_with(|_| {});
const LIMIT_MS: u64 = 60_000;
/// 2026-12-24T12:00:00Z
const NOW: i64 = 1_798_113_600_000;

/// What the working-tree section hands on.
struct Touched {
    changed: Vec<String>,
    commits: String,
}

fn section(ctx: &mut Ctx, run: impl Fn(&mut Ctx)) -> String {
    let from = ctx.out.len();
    run(ctx);
    ctx.out[from..].join("\n")
}

fn port(call: &Call, touched: &Touched) -> Value {
    let mut ctx = Ctx::new(call, &NEVER);
    ctx.changed = touched.changed.clone();
    ctx.recent_commits = touched.commits.clone();
    let built = section(&mut ctx, work::in_flight);
    let built: Vec<&str> = built.lines().filter(|line| line.contains("built-but-unticked")).collect();
    json!({
        "unread": section(&mut ctx, decision_facts::notice),
        "ruled": section(&mut ctx, ruled::section),
        "signed": section(&mut ctx, signed::section),
        "identity": section(&mut ctx, settled::identity),
        "promotion": section(&mut ctx, promotion::section),
        "standing": section(&mut ctx, settled::standing),
        "recent": section(&mut ctx, decisions::recent),
        "kit": section(&mut ctx, kit_decisions::section),
        "built": built.join("\n"),
        "governs": section(&mut ctx, governs::section),
    })
}

fn javascript(call: &Call, kit: &str, cache: &str, touched: &Touched) -> Value {
    node(
        "process.env.CLAUDE_KIT_CACHE_DIR = input.cache;
        const { root, now, changed } = input;
        const orient = (name) => import(`./hooks/legacy/lib/orient/${name}.mjs`);
        const { ruledNotBuilt, ruledNotBuiltLines } = await orient('ruled-not-built');
        const { signedNotBuilt, signedNotBuiltLines } = await orient('signed-not-built');
        const { decisionViews, recentSection, standingSection } = await orient('decisions');
        const recent = [];
        const { clip } = await orient('common');
        const { promotionLines } = await import('./scripts/decision-promotion.mjs');
        const { recentKitDecisions } = await import('./scripts/kit-decisions.mjs');
        const { builtButUnticked } = await import('./scripts/landed.mjs');
        const { governing } = await import('./scripts/q-governing.mjs');
        const { collectItems } = await import('./scripts/db-parse.mjs');
        const views = decisionViews(root);
        const first = views.foundationalDecisions();
        const identity = first.length ? ['--- PROJECT IDENTITY (foundational — ALWAYS true; this is what the project IS; cite, never contradict) ---', ...first.map((m) => `  ${m.id ? m.id + ' — ' : ''}${clip(m.title, 140)}`), ''] : [];
        const out = [];
        const standing = standingSection({ out }, views, changed.join(' ') + ' ' + input.commits, changed);
        const built = builtButUnticked(root);
        const lines = built.slice(0, 5).map((r) => `    [${r.status}] ${r.id} built-but-unticked (${r.count} landed commits) — ${clip(r.title, 120)}`);
        if (built.length > 5) lines.push(`    +${built.length - 5} more built-but-unticked — q show <id> prints LANDED COMMITS`);
        const files = changed.filter((p) => /\\.[a-z0-9]+$/i.test(p));
        const already = new Set([...(standing ? standing.shownIds : []), ...first.map((m) => m.id)]);
        const fresh = files.length ? governing(collectItems(root), files).filter((r) => !already.has(r.id)) : [];
        print({
          unread: '',
          ruled: ruledNotBuiltLines(ruledNotBuilt(root, now)).join('\\n'),
          signed: signedNotBuiltLines(signedNotBuilt(root)).join('\\n'),
          identity: identity.join('\\n'),
          promotion: promotionLines(root, { kitRoot: input.kit, registry: input.registry }).join('\\n'),
          standing: out.join('\\n'),
          recent: (recentSection({ out: recent }, views, ''), recent.join('\\n')),
          kit: recentKitDecisions(root, { now, kitRoot: input.kit }).join('\\n'),
          built: lines.join('\\n'),
          governs: fresh.length ? `\\n--- GOVERNS what you're touching: ${fresh.length} item(s) — q governing <path> to inspect ---` : '',
        });",
        &json!({
            "root": call.root(), "now": NOW, "kit": kit, "cache": cache, "registry": call.env.get("CLAUDE_KIT_REGISTRY"),
            "changed": touched.changed, "commits": touched.commits,
        }),
    )
}

fn call(root: &str, kit: &str, db: &str, registry: &str) -> Call {
    let start = json!({ "hook_event_name": "SessionStart", "source": "startup", "session_id": "s1", "cwd": root });
    TestCall::new(start)
        .cwd(root)
        .kit_root(kit)
        .now_ms(NOW)
        .env("CLAUDE_KIT_DB", db)
        .env("CLAUDE_KIT_REGISTRY", registry)
        .env("CLAUDE_KIT_BUG_STORE", kit)
        .build()
}

fn run(program: &str, args: &[&str], cwd: &str) {
    let ran = run_program(&Program { program, args, cwd, env: &Env::from_process(), stdin: None, limit_ms: Some(LIMIT_MS) });
    assert!(ran.succeeded(), "{program} {args:?}: {:?} {}", ran.ending, String::from_utf8_lossy(&ran.stderr));
}

struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new(label: &str) -> Fixture {
        let dir = TempDir::new(label);
        dir.write("registry.json", "{\"projects\":{}}");
        dir.write("kit/.ai/config.yml", "ids:\n  key: KIT\n");
        dir.write("repo/.ai/config.yml", "ids:\n  key: ZZ\n");
        run("git", &["init", "-q"], &dir.path("repo"));
        Fixture { dir }
    }

    fn decision(&self, id: &str, front: &str) {
        self.item("repo", "decisions", id, front, "body");
    }

    fn ticket(&self, id: &str, front: &str, body: &str) {
        self.item("repo", "tickets", id, front, body);
    }

    fn item(&self, project: &str, store: &str, id: &str, front: &str, body: &str) {
        self.dir.write(&format!("{project}/.ai/{store}/{id}-a.md"), &format!("---\nid: {id}\n{front}\n---\n{body}\n"));
    }

    fn hydrate(&self, scripts: &str) {
        for project in ["kit", "repo"] {
            let script = format!("{scripts}/hydrate-db.mjs");
            run("node", &[&script, "--root", &self.dir.path(project), "--db", &self.dir.path("kit.sqlite")], KIT);
        }
    }

    fn call(&self) -> Call {
        call(&self.dir.path("repo"), &self.dir.path("kit"), &self.dir.path("kit.sqlite"), &self.dir.path("registry.json"))
    }

    fn both(&self, touched: &Touched) -> (Value, Value) {
        let call = self.call();
        (port(&call, touched), javascript(&call, &self.dir.path("kit"), &self.dir.path("cache"), touched))
    }
}

fn filled(label: &str) -> Fixture {
    let f = Fixture::new(label);
    let long = "a long title ".repeat(14);
    f.decision("ZZ-D001", "title: a racing game\nstanding: true\nfoundational: yes\ndate: 2026-01-01");
    f.decision("ZZ-D002", &format!("title: {long}\nstanding: true\ndate: 2026-12-01\nimplemented_by:"));
    f.decision("ZZ-D003", "title: roads curve\nstanding: true\nscope: Roads\ndate: 2026-12-02\nimplemented_by:\nno_work: a rule");
    f.decision("ZZ-D004", "title: glob in scope\nstanding: true\npaths: src/world/*.rs, docs/**");
    f.decision("ZZ-D005", "title: glob elsewhere\nstanding: true\nscope: audio\npaths: src/audio/*");
    f.decision("ZZ-D006", "title: was standing\nstanding: true");
    f.decision("ZZ-D007", "title: replaces it\nstanding: yes\nscope: zebra\nsupersedes: ZZ-D006, ZZ-D005 (clause 2)");
    f.decision("ZZ-D008", "title: rejected replacement\nsupersedes: ZZ-D002\nstatus: rejected\nimplemented_by:\ndate: 2026-01-01");
    f.decision("ZZ-D009", "title: the hooks run the broker\ndate: 2026-12-03\nimplemented_by:");
    f.decision("ZZ-D010", "title: the framework owns it\ndate: 2026-12-03\nimplemented_by: ZZ-T001");
    f.decision("ZZ-D011", "title: a cited dispatch rule\ndate: 2026-12-05");
    f.decision("ZZ-D012", "title: promoted hook rule\npromoted: KIT-D001\nimplemented_by:\ndate: 2026-12-05");
    f.decision("ZZ-D013", "title: ruled today\nimplemented_by:\ndate: 2026-12-24");
    f.decision("ZZ-D014", "title: no date\nimplemented_by:");
    f.decision("ZZ-D015", "title: quiet\nsummary: says orient does it\ndate: 2026-12-06\nstanding: trueish");
    for n in 20..32 {
        f.decision(&format!("ZZ-D0{n}"), &format!("title: waits {n}\nimplemented_by:\ndate: 2026-11-{n}"));
    }
    f.decision("ZZ-D032", "title: the last\ndate: 2026-12-01\nsupersedes: ZZ-D030, ZZ-D029 (clause 1)");
    f.decision("ZZ-D033", "standing: true\ndate: 2026-12-01\nsupersedes: ZZ-D031");
    f.item("kit", "decisions", "KIT-D001", "title: old\ndate: 2026-01-01", "cites ZZ-D011, not ZZ-D0091");
    for n in 2..7 {
        f.item("kit", "decisions", &format!("KIT-D00{n}"), &format!("title: {long}\ndate: 2026-12-2{n}"), "body");
    }
    f.ticket("ZZ-T001", "title: signed\nstatus: todo\nsigned_by: ZZ-D010\nfiles: [src/world, tools/x.mjs]", "## History\n- [2026-12-01 10:00] (landed) abcdef1 x\n- [2026-12-02 10:00] (landed) abcdef2 y\n- [2026-12-02 10:00] (landed) none");
    f.ticket("ZZ-T002", "title: built\nstatus: review\nsigned_by: ZZ-D010\nfiles: [src/world/a.rs]", "## History\n- [2026-12-01 10:00] (landed) abcdef1 x");
    f.ticket("ZZ-T003", "title: retired\nstatus: todo\nsuperseded_by: ZZ-T001\nfiles: [src/world/a.rs]", "x");
    f.ticket("ZZ-T010", "title: later\nstatus: doing\nsigned_by: ZZ-D011", "x");
    f.ticket("ZZ-T009", "title: no status\nsigned_by: ZZ-D011", "x");
    f
}

fn touched(changed: &[&str], commits: &str) -> Touched {
    Touched { changed: changed.iter().map(|c| c.to_string()).collect(), commits: commits.to_string() }
}

#[test]
fn every_section_says_what_the_javascript_says() {
    let f = filled("orient-front");
    f.hydrate(&format!("{KIT}/scripts"));
    for (changed, commits, governed) in [
        (&["src/world/a.rs", "docs/deep/b.md", "Makefile"][..], "abc fix the roads", true),
        // Its one governing decision is already listed as standing.
        (&["src/audio/deep/a.rs", "tools"][..], "", false),
        (&["src\\world\\a.rs"][..], "", true),
        (&["other.txt"][..], "zebra", false),
        (&[][..], "", false),
    ] {
        let (port, javascript) = f.both(&touched(changed, commits));
        assert_eq!(port, javascript, "{changed:?}");
        assert_eq!(port["governs"] != "", governed, "{changed:?}: {port}");
        assert!(port["recent"].as_str().expect("text").contains("SUPERSEDED BY ZZ-D032"), "{port}");
        for name in ["ruled", "signed", "identity", "promotion", "standing", "kit", "built"] {
            assert_ne!(port[name], "", "the fixture shows {name}");
        }
    }
}

#[test]
fn an_item_an_older_kit_version_refreshed_is_named_not_judged() {
    let f = filled("orient-front-older");
    f.hydrate(&format!("{KIT}/scripts"));
    f.decision("ZZ-D001", "title: something else\nstanding: false");
    f.ticket("ZZ-T010", "title: later, unsigned\nstatus: doing", "x");
    let older = f.dir.path("older");
    std::fs::create_dir_all(&older).expect("a folder");
    let tar = f.dir.path("older.tar");
    run("git", &["archive", "-o", &tar, "b6c74b07", "scripts", "hooks", "package.json"], KIT);
    run("tar", &["-xf", "../older.tar"], &older);
    f.hydrate(&format!("{older}/scripts"));

    let said = port(&f.call(), &touched(&["src/world/a.rs"], ""));
    assert_eq!(said["identity"], "", "never the old fields");
    assert!(said["unread"].as_str().expect("text").contains("decisions 1 (ZZ-D001)"), "{said}");
    let signed = said["signed"].as_str().expect("text");
    assert!(signed.contains("tickets 1 (ZZ-T010)") && !signed.contains("later"), "{signed}");
    assert!(said["governs"].as_str().expect("text").contains("2 more not judged"), "{said}");

    let read = node(
        "const { fill } = await import('./scripts/hydrate-fill.mjs');
        print(await fill({ dbPath: input.db, sources: [{ root: input.root, aiDir: `${input.root}/.ai` }] }));",
        &json!({ "db": f.dir.path("kit.sqlite"), "root": f.dir.path("repo") }),
    );
    assert_eq!(read, 2, "the two files the older version read");
    assert_eq!(port(&f.call(), &touched(&["src/world/a.rs"], ""))["unread"], "");
}

#[test]
fn a_database_with_no_frontmatter_table_says_so() {
    let f = filled("orient-front-none");
    f.hydrate(&format!("{KIT}/scripts"));
    let call = f.call();
    let mut elsewhere = call.clone();
    elsewhere.env.set("CLAUDE_KIT_DB", &f.dir.path("absent.sqlite"));
    let said = port(&elsewhere, &touched(&["src/world/a.rs"], ""));
    for name in ["unread", "signed", "governs"] {
        assert!(said[name].as_str().expect("text").contains("could not check"), "{name}: {said}");
    }
}

#[test]
fn standing_decisions_are_not_called_out_of_scope_before_git_is_read() {
    let f = filled("orient-front-git");
    f.hydrate(&format!("{KIT}/scripts"));
    let call = f.call();
    let mut ctx = Ctx::new(&call, &NEVER);
    ctx.git_unread.push("project (repo)".into());
    settled::standing(&mut ctx);
    let text = ctx.out.join("\n");
    assert!(text.contains("not found in scope, the git state of project (repo) not being read yet"), "{text}");
}

#[test]
fn the_scope_line_and_the_patterns_are_the_javascripts() {
    let counts = [("KIT", 837), ("RDG", 12), ("AA", 12), ("GG", 7), ("B", 3), ("C", 2), ("D", 1), ("E", 1)];
    let said = node(
        "const { scopeSummary } = await import('./hooks/legacy/lib/orient/scope-summary.mjs'); print(input.map((n) => scopeSummary(new Map(n))));",
        &json!([counts[..], counts[..2]]),
    );
    let mine = |counts: &[(&str, usize)]| scopes::summary(counts.iter().map(|(scope, count)| (scope.to_string(), *count)).collect());
    assert_eq!(json!([mine(&counts), mine(&counts[..2])]), said);

    let patterns = ["src/world/*", "src", "src/world/City.ts", "*", "rust/*", "src/*/a.*", "./src/world/", "SRC/W*d/city.ts", "a*b*c", "src/w(o)rld/*", "*.ts", ""];
    let files = ["src/world/City.ts", "src/world", "src", "rust", "srcs/a.ts", "a/x/b/c", "src\\world\\a.rs", "aXbYc", "abc", "ab"];
    let cases: Vec<(&str, &str)> = patterns.iter().flat_map(|p| files.iter().map(move |f| (*p, *f))).collect();
    let said = node(
        "const { governing } = await import('./scripts/q-governing.mjs');
        print(input.map(([p, f]) => governing([{ id: 'A-T1', store: 'tickets', status: 'todo', files: [p] }], [f]).length > 0));",
        &json!(cases),
    );
    for ((pattern, file), wanted) in cases.iter().zip(said.as_array().expect("answers")) {
        assert_eq!(json!(governs::covers(pattern, file)), *wanted, "{pattern:?} over {file:?}");
    }
}

/// `CLAUDE_KIT_DB=<a filled copy> CLAUDE_KIT_REGISTRY=<the machine's> cargo test --release -p hook-orient --test decisions -- --ignored --nocapture`
#[test]
#[ignore = "reads this machine's projects and a copy of its database"]
fn on_this_machines_projects() {
    let db = std::env::var("CLAUDE_KIT_DB").expect("a copy of the database");
    assert!(!db.contains("claude-kit-cache"), "a copy, never the shared one");
    let registry = std::env::var("CLAUDE_KIT_REGISTRY").expect("the registry");
    let projects: Value = serde_json::from_str(&std::fs::read_to_string(&registry).expect("readable")).expect("JSON");
    let projects = projects["projects"].as_object().expect("projects");
    let kit = projects["claude-kit"].as_str().expect("the kit");
    let cache = TempDir::new("orient-front-machine");
    let touched = touched(&["rust/crates/hook-orient/src/lib.rs", "src/main.rs", "hooks/orient.mjs"], "abc hooks and roads");
    for (name, root) in projects {
        let root = root.as_str().expect("a path");
        if !std::path::Path::new(root).join(".ai/config.yml").exists() {
            continue;
        }
        let mut call = call(root, kit, &db, &registry);
        let wanted = javascript(&call, kit, &cache.path("cache"), &touched);
        call.env = call.env.for_event();
        let mut spent = Vec::new();
        for round in 0..2 {
            let mut ctx = Ctx::new(&call, &NEVER);
            ctx.changed = touched.changed.clone();
            let steps: [(&str, fn(&mut Ctx)); 9] = [
                ("notice", decision_facts::notice),
                ("ruled", ruled::section),
                ("signed", signed::section),
                ("identity", settled::identity),
                ("promotion", promotion::section),
                ("standing", settled::standing),
                ("kit", kit_decisions::section),
                ("open work", work::in_flight),
                ("governs", governs::section),
            ];
            for (step, run) in steps {
                let started = std::time::Instant::now();
                run(&mut ctx);
                if round == 1 {
                    spent.push(format!("{step} {:.1}", started.elapsed().as_secs_f64() * 1e3));
                }
            }
            call.env = call.env.for_event();
        }
        println!("== {name}: ms {}", spent.join(", "));
        let said = port(&call, &touched);
        for (section, wanted) in wanted.as_object().expect("sections") {
            if said[section] != *wanted {
                println!("-- {section}\nRUST {}\nJS   {}", said[section].as_str().unwrap_or(""), wanted.as_str().unwrap_or(""));
            }
        }
    }
    let env = call(kit, kit, &db, &registry).env;
    println!("open: {}", scopes::summary(open_counts(&env).expect("counts")));
    println!("fronts: {}", fronts(&env, "KIT", &Wanted::default()).expect("fronts").len());
}
