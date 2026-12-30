//! What the reminder lines print, end with and leave in a store, against `recorded/`: the answers of the script they
//! replaced. Days are on record as so many from the day of the run.

#[path = "../../kit-files/tests/bench/recorded.rs"]
mod recorded;

use std::fs;
use std::sync::LazyLock;

use hook_core::testing::TempDir;
use kit_base::clock::Clock;
use kit_base::iso_time::iso_string;
use kit_base::time::MS_PER_DAY;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use kit_store::store_writes::{stamp_of, verbs_left};
use kit_store::turn_state::TurnStore;
use recorded::Recorded;
use regex::Regex;
use serde_json::json;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const FOLDER: &str = "repo/.ai/reminders";
/// The days around today a line of these tests can name.
const DAYS_NAMED: i64 = 40;

/// The minute and second of a run.
static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4}-\d\d-\d\d)[T ]\d\d:\d\d(:\d\dZ)?").expect("a pattern"));

/// The day so many days from today.
fn day(from_today: i64) -> String {
    iso_string(Clock::system().now_ms + from_today * MS_PER_DAY)[..10].to_string()
}

struct Store {
    dir: TempDir,
    record: Option<Recorded>,
}

impl Store {
    /// Stores whose lines are checked against the record `label`.
    fn new(label: &str) -> Store {
        Store { record: Some(Recorded::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded"), label)), ..Store::unrecorded() }
    }

    fn unrecorded() -> Store {
        let dir = TempDir::new("rem");
        for (project, key) in [("repo", "TST"), ("other-project", "OTH")] {
            dir.write(&format!("{project}/.ai/config.yml"), &format!("ids:\n  key: \"{key}\"\n  pad: 3\n"));
        }
        fs::create_dir_all(dir.path("repo/src")).expect("a folder");
        fs::create_dir_all(dir.path("none")).expect("a folder");
        let other = dir.path("other-project").replace('\\', "/");
        dir.write("registry.json", &format!("{{\"projects\":{{\"other-project\":\"{other}\"}}}}"));
        Store { dir, record: None }
    }

    fn plain(&self, text: &str) -> String {
        let text = text.replace(self.dir.path("").trim_end_matches(['/', '\\']), "<dir>");
        CLOCK.replace_all(&text, "$1 <time>").into_owned()
    }

    fn say(&self, line: &[&str], cwd: &str) -> Answer {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_REGISTRY", &self.dir.path("registry.json"));
        env.set("CLAUDE_KIT_TURN_STATE", &self.dir.path("turns"));
        let args = line.iter().map(|word| (*word).to_string()).collect();
        let said = kit_records::rem::run(&Call::new(args, self.dir.path(cwd), env, KIT.to_string(), Clock::system().now_ms)).expect("it answers every line");
        Answer { stdout: self.plain(&said.stdout), stderr: self.plain(&said.stderr), code: said.code }
    }

    /// The reminders of both projects: name and text.
    fn files(&self) -> Vec<(String, String)> {
        let folders = ["repo", "other-project"].map(|project| self.dir.path(&format!("{project}/.ai/reminders")));
        let entries = folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flat_map(|entries| entries.flatten());
        let mut files: Vec<_> = entries.map(|entry| (entry.file_name().to_string_lossy().into_owned(), self.plain(&fs::read_to_string(entry.path()).expect("a file")))).collect();
        files.sort();
        files
    }

    fn write(&self, name: &str, head: &str) {
        let text = format!("---\n{head}\n---\n\n## Runbook\n\n## History\n- [2026-01-01 00:00] (created)\n\n## After\nmore\n");
        self.dir.write(&format!("{FOLDER}/{name}"), &text);
    }

    fn agree(&self, line: &[&str]) -> Answer {
        self.agree_in(line, "repo/src")
    }

    /// The answer and the reminders after it are those on record.
    fn agree_in(&self, line: &[&str], cwd: &str) -> Answer {
        let answer = self.say(line, cwd);
        let undated = |text: &str| (-DAYS_NAMED..=DAYS_NAMED).fold(text.to_string(), |text, at| text.replace(&day(at), &format!("<today{at:+}>")));
        let files: Vec<_> = self.files().iter().map(|(name, text)| json!([name, undated(text)])).collect();
        let record = self.record.as_ref().expect("a store with a record");
        record.check(json!({ "line": line, "code": answer.code, "stdout": undated(&answer.stdout), "stderr": undated(&answer.stderr), "files": files }));
        answer
    }
}

#[test]
fn a_reminder_is_made_done_put_off_and_muted_the_same() {
    let store = Store::new("rem-verbs");
    for line in [
        &["list"] as &[&str],
        &["list", "--all"],
        &["add", "Cut a weekly release", "--every", "7", "--runbook", "gh workflow run release.yml"],
        &["add", "Wärme", "the", "cache!", "--every=30"],
        &["-e", "2"],
        &["add", "-e", "2", "!!", "-r", "two\nlines"],
        &["add", "A title that is far longer than the forty-eight letters a file name takes", "--every"],
        &["list"],
        &["done", "REM-001"],
        &["done", "rem-001"],
        &["snooze", "REM-002", "3"],
        &["snooze", "REM-002", "4 days"],
        &["disable", "REM-003"],
        &["list"],
        &["ls", "-a"],
        &["enable", "REM-003"],
        &["add", "elsewhere", "--project", "oth"],
        &["add", "elsewhere again", "--project=other-project"],
        &["list", "-p", "OTHER-PROJECT"],
    ] {
        store.agree(line);
    }
    assert_eq!(store.files().len(), 6);
}

#[test]
fn a_misused_line_is_refused_the_same() {
    let store = Store::new("rem-refusals");
    store.agree(&["add", "one"]);
    for line in [
        &[] as &[&str],
        &["throw"],
        &["--project", "nowhere", "list"],
        &["add"],
        &["add", " "],
        &["add", "x", "--every", "0"],
        &["add", "x", "--every", "often"],
        &["done"],
        &["done", "REM-009"],
        &["snooze"],
        &["snooze", "REM-001"],
        &["snooze", "REM-001", "-2"],
        &["enable"],
        &["disable", "none"],
    ] {
        assert_eq!(store.agree(line).code, 1, "{line:?}");
    }
    assert_eq!(store.agree_in(&["list"], "none").code, 1);
    assert_eq!(store.agree(&["add", "--help"]).code, 0);
}

#[test]
fn the_state_of_each_reminder_is_told_the_same() {
    let store = Store::new("rem-states");
    store.write("REM-001-a.md", &format!("id: REM-001\ntitle: \"overdue\"\nevery_days: 7\nlast_done: {}\nenabled: true", day(-10)));
    store.write("REM-002-b.md", &format!("id: REM-002\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(-10), day(2)));
    store.write("REM-003-c.md", &format!("title: by its file name\nlast_done: {}", day(-7)));
    store.write("REM-004-d.md", &format!("id: REM-004\ntitle: muted\nevery_days: 3\nlast_done: {}\nenabled: No", day(-30)));
    store.write("REM-005-e.md", "id: REM-005\ntitle: never done\nevery_days: x");
    store.write("REM-006-f.md", &format!("id: REM-006\ntitle: put off before\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(-9), day(-1)));
    store.write("REM-007-g.md", &format!("id: REM-007\ntitle: later\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(0), day(2)));
    store.write("_TEMPLATE.md", "id: REM-000\ntitle: no reminder");
    let told = store.agree(&["list", "--all"]).stdout;
    for state in ["DUE 3d overdue", "snoozed→", "DUE today", "disabled", "no last_done", "in 7d"] {
        assert!(told.contains(state), "{state}: {told}");
    }
    store.agree(&["done", "REM-005"]);
    store.agree(&["snooze", "REM-003", "1"]);
    assert!(store.agree(&["add", "the next one"]).stdout.contains("REM-008"));
}

/// The check of shell calls names a change of the store that no verb recorded as a write by hand.
#[test]
fn what_it_writes_is_on_record_as_a_verbs_own() {
    let store = Store::unrecorded();
    let turns = TurnStore { dir: store.dir.path("turns"), ..TurnStore::of(&Env::from_process()) };
    let since = Clock::system().now_ms;
    assert_eq!(store.say(&["add", "one"], "repo").code, 0);
    let file = store.dir.path(&format!("{FOLDER}/REM-001-one.md"));
    let added = stamp_of(&file);
    assert!(added.is_some() && verbs_left(&turns, &file, None, added, since), "added");
    assert_eq!(store.say(&["done", "REM-001"], "repo").code, 0);
    assert!(verbs_left(&turns, &file, added, stamp_of(&file), since), "done");
    fs::write(&file, "by hand").expect("written");
    assert!(!verbs_left(&turns, &file, added, stamp_of(&file), since), "and one by hand is not");
}

#[test]
fn a_file_with_windows_line_ends_keeps_them() {
    let store = Store::unrecorded();
    store.dir.write(&format!("{FOLDER}/REM-001-a.md"), "---\r\nid: REM-001\r\ntitle: a\r\nlast_done: 2026-01-01\r\n---\r\n\r\n## History\r\n- one\r\n");
    assert_eq!(store.say(&["done", "REM-001"], "repo").code, 0);
    let (_, text) = store.files().remove(0);
    assert!(text.contains(&format!("last_done: {}\r\n", day(0))) && text.contains("- one\r\n- [") && !text.replace("\r\n", "").contains('\n'), "{text:?}");
}
