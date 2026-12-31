//! The verbs about work items through this program and through the JavaScript, each with a database of its own: the same
//! output, error text and exit code. This program finds no other to start, so it answers every line itself.
//!
//! `the_real_stores_are_answered_the_same` asks from the project folder `KIT_PARITY_CWD`. It only reads the stores of this
//! machine.

mod machine;

use std::path::{Path, PathBuf};

use machine::{difference, item, write, Machine};

/// What the usage tells of this program alone, and the JavaScript's words in its place.
const TOLD_HERE: [(&str, &str); 2] = [
    ("(code, sym, file, lines, value) never", "(code, sym, file, lines) never"),
    (
        "--draft <file> [<file> ...]   dry run of every check of that gate on a draft, each failure with its fix; several\n                              drafts are answered one by one under their names, then \"N of M drafts passed\" (KIT-T1451, KIT-T1733, KIT-T2644)",
        "--draft <file>   dry run of every check of that gate on a draft, each failure with its fix (KIT-T1451, KIT-T1733)",
    ),
];

/// Lines asked at the same time.
const ASKERS: usize = 6;

fn words(line: &str) -> Vec<String> {
    line.split(' ').filter(|word| !word.is_empty()).map(str::to_string).collect()
}

fn differs(machine: &Machine, words: &[String], cwd: &Path) -> Option<String> {
    difference(words, &machine.node(words, cwd), &machine.rust_alone(words, cwd))
}

/// Asks each line on both sides. The first goes alone, for it fills the two databases; the others only read them.
fn assert_alike(machine: &Machine, lines: &[Vec<String>], cwd: &Path) {
    let (first, others) = lines.split_first().expect("lines to ask");
    let mut found: Vec<String> = differs(machine, first, cwd).into_iter().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let ask = || {
        let mine = std::iter::from_fn(|| others.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        mine.filter_map(|line| differs(machine, line, cwd)).collect::<Vec<_>>()
    };
    found.extend(std::thread::scope(|scope| {
        let askers: Vec<_> = (0..ASKERS).map(|_| scope.spawn(ask)).collect();
        askers.into_iter().flat_map(|asker| asker.join().unwrap()).collect::<Vec<_>>()
    }));
    println!("{} lines asked from {}, {} differ", lines.len(), cwd.display(), found.len());
    assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
}

/// The day `ago` days before today.
fn day(ago: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    kit_base::iso_time::iso_string(now - ago * kit_base::time::MS_PER_DAY)[..10].to_string()
}

/// [`Machine::with_projects`] with links between the items, events, captures, comments and a question that was asked.
fn with_history(name: &str) -> (Machine, PathBuf) {
    let machine = Machine::with_projects(name);
    let road = machine.0.join("road");
    let ai = |path: &str| road.join(".ai").join(path);
    let (now, week) = (day(0), day(9));
    let bend = format!(
        "Retire the old bend as the product's truth.\n\n## History\n- [{week} 10:00] (created) made\n- [{now} 00:01] (status) todo -> doing\n- [{now} 00:02] (status) doing -> todo\n\
         - [{now} 00:03] (comment) @ann: look here @Claude\n- [{now} 00:04] (comment) @bob: first line (full comment #2 in ## Notes)\n\n## Notes\n### comment #2 [{now} 00:04] @bob\nfirst line\nand @claude again\n### other\nx"
    );
    write(&ai("tickets/RD-T002-bend.md"), &item("id: RD-T002\ntitle: Bend \"two\"\ntype: bug\nstatus: doing\npriority: medium\nparent: RD-T001\nlinks: [RD-D001, SEA-T001]\nfiles: [src/bend.rs, src/gone.rs, docs/*]\ncausing_commit: abcdef1", &bend));
    let fixed = format!("See [[RD-D002]].\n\n- [{now} 00:05] (fixed) 1234567 the bend\n- [{now} 00:06] (status) review");
    write(&ai("tickets/RD-T003-fix.md"), &item("id: RD-T003\ntitle: Fix\ntype: regression\nstatus: review\nregressed_from: RD-T002\nfixed_commit: 1234567\nsupersedes: RD-T004\nparent: RD-T099", &fixed));
    write(&ai("tickets/RD-T004-old.md"), &item(&format!("id: RD-T004\ntitle: Old\ntype: bug\nstatus: todo\nsuperseded_by: RD-T003\ncreated: {week}"), "Gone."));
    write(&ai("tickets/RD-T010-late.md"), &item(&format!("id: RD-T010\ntitle: \"{}\"\ntype: chore\nstatus: todo\npriority: high\ncreated: {now}", "A long title that goes on and on ".repeat(4)), "Later."));
    write(&ai("tickets/archive/RD-T005-done.md"), &item("id: RD-T005\ntitle: Done\ntype: bug\nstatus: done", "Done."));
    write(&ai("decisions/RD-D002-kerb.md"), &item(&format!("id: RD-D002\ntitle: Kerbs\nstatus: decided\ndate: {now}\nscope: src\npaths: docs/*, tests\nsummary: Kerbs are grey"), "**Decision:** Grey."));
    write(&ai("questions/RD-Q001-wide.md"), &item("id: RD-Q001\ntitle: How wide?\ntype: Q\nstatus: todo", &format!("**Q:** How wide?\n\n## History\n- [{now} 00:07] (asked) sess-a\n")));
    write(&ai(&format!("inbox/{now}-0100-lamp.md")), "(idea) A lamp at the bend\n\ntopic: lamps\nsession: s1\n");
    write(&ai(&format!("inbox/{week}-0200-lamp.md")), &format!("(bug)   The lamp is out {}\ntopic: lamps\n", "and out ".repeat(20)));
    write(&ai("inbox/loose.md"), "\n\nno type here\n");
    write(&ai("notes/RD-N002.md"), &item("id: RD-N002\ntitle: Fog\ntopic: fog", "Fog."));
    write(&ai("decisions/RD-D003-verge.md"), &format!("## {week}  A verge by the road  [RD-D003]\n\nGrass.\n"));
    write(&ai("read-receipts.json"), "{\"version\":1,\"acks\":[{\"ref\":\"RD-T002#1\",\"agent\":\"claude\"}]}\n");
    (machine, road)
}

#[test]
fn every_verb_is_answered_as_the_javascript_answers_it() {
    let (machine, road) = with_history("work-verbs");
    let lines = [
        "open", "open all", "open sea", "open --limit 1", "open --limit=2", "open --limit x", "open --limit", "open --status doing,review", "open --status done", "open --status", "open --status=",
        "open --scope sea", "open --project road", "open --project nowhere", "open --scope", "--json open", "inbox", "inbox all", "inbox --older-than 3d", "inbox --older-than=200h",
        "inbox --older-than soon", "inbox --older-than", "--json inbox", "confirmations", "confirmations sea", "recent", "recent 30d", "recent 1", "recent all 30", "recent sea 30d", "recent 30d --limit 1",
        "recent --limit 0", "--json recent 30d", "trail RD-T003", "trail RD-T002", "trail RD-D001", "trail NO-T1", "trail", "--json trail RD-T002", "orphans", "orphans all", "rundown", "rundown all",
        "children RD-T001", "children", "backlinks RD-D001", "backlinks RD-T002", "by-commit 1234567", "by-commit abcdef1", "doc-trail RD-T002", "doc-trail RD-T010", "regressions", "--json regressions", "supersedes", "integrity",
        "--json integrity", "next-id RD ticket", "next-id RD D", "next-id NEW notes", "next-id", "next-id RD", "next-id RD thing", "similar bend width", "similar --store decisions kerbs", "similar --scopes SEA harbour bend",
        "similar a", "governing src/bend.rs", "governing docs", "governing ./tests/", "governing nowhere", "governing", "--json governing src/bend.rs", "drift", "mentions claude", "mentions Ann", "mentions", "topics",
        "topic lamps", "topic none", "topic", "--topic fog", "open --topic lamps", "sql SELECT id, num FROM items ORDER BY id", "sql select count(*) c, 1.5 half, 2.0 two, null nothing", "sql DELETE FROM items", "sql SELECT nothing FROM items",
        "sql", "sql PRAGMA table_info(items)", "--json sql SELECT id, archived FROM items ORDER BY id", "verify", "verify all", "--json verify sea",
    ];
    assert_alike(&machine, &lines.map(words), &road);
    assert_alike(&machine, &["open", "recent 30d", "inbox", "rundown", "topics", "governing src"].map(words), &machine.0);
    assert_alike(&machine, &["open", "governing src/bend.rs"].map(words), &road.join("src"));
}

#[test]
fn the_usage_is_told_as_the_javascript_tells_it() {
    let machine = Machine::with_projects("work-usage");
    let road = machine.0.join("road");
    assert_alike(&machine, &["recent --help", "gates --help", "sessions --help", "open --json --help", "sql --help", "fts --help"].map(words), &road);
    for line in ["", "--help", "-h", "help", "nothing --help"].map(words) {
        let (mut old, mut new) = (machine.node(&line, &road), machine.rust_alone(&line, &road));
        // The last verb and `value` are this program's alone.
        for text in [&mut new.stdout, &mut new.stderr] {
            let told = String::from_utf8_lossy(text);
            let mut shared = told.split_once("  records [").map_or(&*told, |(shared, _)| shared).to_string();
            if let (Some(value), Some(next)) = (shared.find("  value <file>"), shared.find("  sym [<name>]")) {
                shared.replace_range(value..next, "");
            }
            *text = TOLD_HERE.iter().fold(shared, |text, (here, there)| text.replace(here, there)).into_bytes();
        }
        // The JavaScript breaks the line where the usage names the sign for a line's end.
        for text in [&mut old.stdout, &mut old.stderr] {
            *text = String::from_utf8_lossy(text).replace("per line, \n in the pattern", "per line, \\n in the pattern").into_bytes();
        }
        assert_eq!(difference(&line, &old, &new), None);
    }
    let whole = machine.rust_alone(&words("code --help"), &road).stdout;
    assert!(String::from_utf8_lossy(&whole).ends_with("--lang rust\n"), "the options of `code` to the last");
}

#[test]
fn a_store_that_lags_is_told_by_verify() {
    let (machine, road) = with_history("work-verify");
    let one_by_one = |lines: &[&str]| lines.iter().for_each(|line| assert_alike(&machine, &[words(line)], &road));
    one_by_one(&["verify", "open"]);
    write(&road.join(".ai/tickets/RD-T001-width.md"), &item("id: RD-T001\ntitle: Changed\nstatus: todo", "Changed."));
    write(&road.join(".ai/tickets/RD-T011-new.md"), &item("id: RD-T011\ntitle: New\nstatus: todo", "New."));
    std::fs::remove_file(road.join(".ai/notes/RD-N001.md")).unwrap();
    one_by_one(&["verify", "--json verify", "verify sea", "open", "verify"]);
}

#[test]
#[ignore = "asks the stores of this machine; name KIT_PARITY_CWD"]
fn the_real_stores_are_answered_the_same() {
    let cwd = PathBuf::from(std::env::var("KIT_PARITY_CWD").expect("KIT_PARITY_CWD is not set"));
    let machine = Machine::empty("work-real");
    let ask = |line: &str| String::from_utf8_lossy(&machine.rust(&words(line), &cwd).stdout).into_owned();
    let key = ask("rundown").split_whitespace().next().unwrap_or_default().to_string();
    let ids: Vec<String> = ask(&format!("sql SELECT id FROM items WHERE scope = '{key}' AND store IN ('tickets','decisions') ORDER BY length(id), id DESC LIMIT 400")).lines().map(str::to_string).collect();
    let commits: Vec<String> = ask(&format!("sql SELECT to_id FROM links WHERE rel = 'fixed_by' AND from_id LIKE '{key}-%' LIMIT 2")).lines().map(str::to_string).collect();
    let step = (ids.len() / 6).max(1);
    let mut lines: Vec<String> = [
        "open", "open all", "open --status review --limit 5", "inbox", "inbox all", "inbox --older-than 7d", "confirmations", "recent", "recent 30d", "recent 30d all", "recent 90d --limit 0", "--json recent", "orphans", "orphans all",
        "rundown", "rundown all", "regressions", "supersedes", "integrity", "governing src", "governing scripts/q.mjs", "governing crates", "drift", "mentions claude", "topics", "topic", "similar missing colour of the road at night",
        "sql SELECT scope, store, count(*) n FROM items GROUP BY scope, store ORDER BY scope, store", "next-id X T",
    ]
    .map(str::to_string)
    .to_vec();
    for id in ids.iter().step_by(step) {
        lines.extend(["trail", "doc-trail", "backlinks", "children"].map(|verb| format!("{verb} {id}")));
    }
    lines.extend(commits.iter().map(|commit| format!("by-commit {commit}")));
    let lines: Vec<Vec<String>> = lines.iter().map(|line| words(line)).collect();
    assert!(!ids.is_empty(), "no items of {key}");
    assert_alike(&machine, &lines, &cwd);
}
