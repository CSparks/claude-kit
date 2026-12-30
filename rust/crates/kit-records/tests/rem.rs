//! The same reminder lines through the JavaScript command and through this library, each on a store of its own: the same
//! output, error text, exit code and files.

use std::fs;
use std::process::Command;
use std::sync::LazyLock;

use hook_core::testing::TempDir;
use kit_base::clock::Clock;
use kit_base::iso_time::iso_string;
use kit_base::time::MS_PER_DAY;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use regex::Regex;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const FOLDER: &str = "repo/.ai/reminders";

/// The minute and second of a run.
static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4}-\d\d-\d\d)[T ]\d\d:\d\d(:\d\dZ)?").expect("a pattern"));

/// The day so many days from today.
fn day(from_today: i64) -> String {
    iso_string(Clock::system().now_ms + from_today * MS_PER_DAY)[..10].to_string()
}

fn node(call: &Call) -> Answer {
    let done = Command::new("node").arg(format!("{KIT}/scripts/rem.mjs")).args(&call.args).current_dir(&call.cwd).env_clear().envs(call.env.iter()).output().expect("node starts");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Answer { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code().unwrap_or(-1) }
}

fn rust(call: &Call) -> Answer {
    kit_records::rem::run(call).expect("it answers every line")
}

struct Side {
    dir: TempDir,
    answer: fn(&Call) -> Answer,
}

impl Side {
    fn new(answer: fn(&Call) -> Answer) -> Side {
        let dir = TempDir::new("rem");
        for (project, key) in [("repo", "TST"), ("other-project", "OTH")] {
            dir.write(&format!("{project}/.ai/config.yml"), &format!("ids:\n  key: \"{key}\"\n  pad: 3\n"));
        }
        fs::create_dir_all(dir.path("repo/src")).expect("a folder");
        fs::create_dir_all(dir.path("none")).expect("a folder");
        let other = dir.path("other-project").replace('\\', "/");
        dir.write("registry.json", &format!("{{\"projects\":{{\"other-project\":\"{other}\"}}}}"));
        Side { dir, answer }
    }

    fn plain(&self, text: &str) -> String {
        let text = text.replace(self.dir.path("").trim_end_matches(['/', '\\']), "<dir>");
        CLOCK.replace_all(&text, "$1 <time>").into_owned()
    }

    fn say(&self, line: &[&str], cwd: &str) -> Answer {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_REGISTRY", &self.dir.path("registry.json"));
        let args = line.iter().map(|word| (*word).to_string()).collect();
        let said = (self.answer)(&Call::new(args, self.dir.path(cwd), env, KIT.to_string(), Clock::system().now_ms));
        // The script also offers the database every write, which holds no reminders, and tells of a store it does not know.
        let stderr = if said.stderr.starts_with("hydrate-db:") { String::new() } else { said.stderr };
        Answer { stdout: self.plain(&said.stdout), stderr: self.plain(&stderr), code: said.code }
    }

    /// The reminders of both projects: name and text.
    fn files(&self) -> Vec<(String, String)> {
        let folders = ["repo", "other-project"].map(|project| self.dir.path(&format!("{project}/.ai/reminders")));
        let entries = folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flat_map(|entries| entries.flatten());
        let mut files: Vec<_> = entries.map(|entry| (entry.file_name().to_string_lossy().into_owned(), self.plain(&fs::read_to_string(entry.path()).expect("a file")))).collect();
        files.sort();
        files
    }
}

struct Sides([Side; 2]);

impl Sides {
    fn new() -> Sides {
        Sides([Side::new(node), Side::new(rust)])
    }

    fn write(&self, name: &str, head: &str) {
        let text = format!("---\n{head}\n---\n\n## Runbook\n\n## History\n- [2026-01-01 00:00] (created)\n\n## After\nmore\n");
        self.0.iter().for_each(|side| drop(side.dir.write(&format!("{FOLDER}/{name}"), &text)));
    }

    fn agree(&self, line: &[&str]) -> Answer {
        self.agree_in(line, "repo/src")
    }

    fn agree_in(&self, line: &[&str], cwd: &str) -> Answer {
        let [old, new] = [0, 1].map(|at| self.0[at].say(line, cwd));
        assert_eq!(new, old, "rem {line:?}");
        assert_eq!(self.0[1].files(), self.0[0].files(), "the files after rem {line:?}");
        new
    }
}

#[test]
fn a_reminder_is_made_done_put_off_and_muted_the_same() {
    let sides = Sides::new();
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
        sides.agree(line);
    }
    assert_eq!(sides.0[1].files().len(), 6);
}

#[test]
fn a_misused_line_is_refused_the_same() {
    let sides = Sides::new();
    sides.agree(&["add", "one"]);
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
        assert_eq!(sides.agree(line).code, 1, "{line:?}");
    }
    assert_eq!(sides.agree_in(&["list"], "none").code, 1);
    assert_eq!(sides.agree(&["add", "--help"]).code, 0);
}

#[test]
fn the_state_of_each_reminder_is_told_the_same() {
    let sides = Sides::new();
    sides.write("REM-001-a.md", &format!("id: REM-001\ntitle: \"overdue\"\nevery_days: 7\nlast_done: {}\nenabled: true", day(-10)));
    sides.write("REM-002-b.md", &format!("id: REM-002\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(-10), day(2)));
    sides.write("REM-003-c.md", &format!("title: by its file name\nlast_done: {}", day(-7)));
    sides.write("REM-004-d.md", &format!("id: REM-004\ntitle: muted\nevery_days: 3\nlast_done: {}\nenabled: No", day(-30)));
    sides.write("REM-005-e.md", "id: REM-005\ntitle: never done\nevery_days: x");
    sides.write("REM-006-f.md", &format!("id: REM-006\ntitle: put off before\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(-9), day(-1)));
    sides.write("REM-007-g.md", &format!("id: REM-007\ntitle: later\nevery_days: 7\nlast_done: {}\nsnooze_until: {}", day(0), day(2)));
    sides.write("_TEMPLATE.md", "id: REM-000\ntitle: no reminder");
    let told = sides.agree(&["list", "--all"]).stdout;
    for state in ["DUE 3d overdue", "snoozed→", "DUE today", "disabled", "no last_done", "in 7d"] {
        assert!(told.contains(state), "{state}: {told}");
    }
    sides.agree(&["done", "REM-005"]);
    sides.agree(&["snooze", "REM-003", "1"]);
    assert!(sides.agree(&["add", "the next one"]).stdout.contains("REM-008"));
}

/// The JavaScript stops at a file with Windows line ends.
#[test]
fn a_file_with_windows_line_ends_keeps_them() {
    let side = Side::new(rust);
    side.dir.write(&format!("{FOLDER}/REM-001-a.md"), "---\r\nid: REM-001\r\ntitle: a\r\nlast_done: 2026-01-01\r\n---\r\n\r\n## History\r\n- one\r\n");
    assert_eq!(side.say(&["done", "REM-001"], "repo").code, 0);
    let (_, text) = side.files().remove(0);
    assert!(text.contains(&format!("last_done: {}\r\n", day(0))) && text.contains("- one\r\n- [") && !text.replace("\r\n", "").contains('\n'), "{text:?}");
}
