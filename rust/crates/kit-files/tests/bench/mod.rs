//! A repo the commands work in, and what they answered there when each was recorded.

mod recorded;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use hook_core::testing::TempDir;
use kit_base::clock::Clock;
use kit_base::jspath::realpath;
use kit_base::Env;
use kit_store::command::{Answer, Call};
use kit_store::tool_writes::{hash_of, record_tool_write, tool_write_proves};
use kit_store::turn_state::TurnStore;
use recorded::Recorded;
use regex::Regex;
use serde_json::json;

type Run = fn(&Call) -> Option<Answer>;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const COMMANDS: [(&str, Run); 3] = [("move-lines", kit_files::move_lines::run), ("restore-tree", kit_files::restore_tree::run), ("duplicates", kit_files::duplicates::run)];
/// How long a scan took.
static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(\.\d+)?m?s\b").expect("a pattern"));
const WHO_AND_WHEN: [(&str, &str); 6] = [
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.com"),
    ("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.com"),
    ("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z"),
];

pub fn numbered(lines: usize, end: &str) -> String {
    (1..=lines).map(|line| format!("line {line}{end}")).collect()
}

pub fn link_folder(to: &str, at: &str) {
    #[cfg(windows)]
    assert!(Command::new("cmd").args(["/c", "mklink", "/J", &at.replace('/', "\\"), &to.replace('/', "\\")]).output().expect("cmd starts").status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a link");
}

fn answer(command: &str, args: Vec<String>, cwd: String, env: &Env) -> Answer {
    let (_, run) = COMMANDS.iter().find(|(known, _)| *known == command).expect("a known command");
    run(&Call::new(args, cwd, env.clone(), KIT.to_string(), Clock::system().now_ms)).expect("it answers every line")
}

pub struct Bench {
    dir: TempDir,
    env: Env,
    record: Option<Recorded>,
}

impl Bench {
    /// A repo whose lines are checked against the record `label`.
    pub fn new(label: &str) -> Bench {
        let record = Recorded::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded"), label);
        Bench { record: Some(record), ..Bench::unrecorded(label) }
    }

    /// One for lines a test judges by itself, with [`Bench::say`].
    pub fn unrecorded(label: &str) -> Bench {
        let dir = TempDir::new(label);
        fs::create_dir_all(dir.path("repo")).expect("the repo's folder");
        fs::create_dir_all(dir.path("outside")).expect("a folder beside the repo");
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_TURN_STATE", &dir.path("turns"));
        let bench = Bench { dir, env, record: None };
        bench.git(&["init", "-q", "-b", "main"]);
        bench.git(&["config", "core.autocrlf", "false"]);
        bench
    }

    pub fn path(&self, below: &str) -> String {
        self.dir.path(below)
    }

    pub fn git(&self, args: &[&str]) -> String {
        let done = Command::new("git").args(args).envs(WHO_AND_WHEN).current_dir(self.path("repo")).output().expect("git starts");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8_lossy(&done.stdout).into_owned()
    }

    /// Puts the file on record as an edit tool's own save.
    pub fn record_save(&self, file: &str) {
        let bytes = fs::read(self.path(&format!("repo/{file}"))).expect("the saved file");
        let root = realpath(&self.path("repo")).expect("the repo");
        record_tool_write(&TurnStore::of(&self.env), &root, file, &hash_of(&bytes), Clock::system().now_ms, "s1|", false);
    }

    /// Whether the file as it is now is on record as a tool's own save.
    pub fn is_recorded(&self, file: &str) -> bool {
        let bytes = fs::read(self.path(&format!("repo/{file}"))).expect("the file");
        let root = realpath(&self.path("repo")).expect("the repo");
        tool_write_proves(&TurnStore::of(&self.env), &root, file, 0, &[hash_of(&bytes)], "", false)
    }

    /// The text without what is this copy's own.
    fn plain(&self, text: &str) -> String {
        let real = realpath(&self.path("")).expect("the copy's folder");
        let forms = [real.clone(), real.replace('\\', "/"), self.path("").trim_end_matches(['/', '\\']).to_string()];
        let text = forms.iter().fold(text.to_string(), |text, form| text.replace(form.as_str(), "<dir>")).replace('\\', "/");
        TIME.replace_all(&text, "<time>").into_owned()
    }

    fn say_in(&self, command: &str, line: &[&str], cwd: &str) -> Answer {
        let filled = |word: &str| word.replace("{dir}", self.path("").trim_end_matches(['/', '\\']));
        let answer = answer(command, line.iter().map(|word| filled(word)).collect(), filled(cwd), &self.env);
        Answer { stdout: self.plain(&answer.stdout), stderr: self.plain(&answer.stderr), code: answer.code }
    }

    pub fn say(&self, command: &str, line: &[&str]) -> Answer {
        self.say_in(command, line, "{dir}/repo")
    }

    /// The answer and the files after it are those on record.
    pub fn agree(&self, command: &str, line: &[&str]) -> Answer {
        self.agree_in(command, line, "{dir}/repo")
    }

    pub fn agree_in(&self, command: &str, line: &[&str], cwd: &str) -> Answer {
        let answer = self.say_in(command, line, cwd);
        let files = self.files().iter().map(|(name, text)| format!("{name}\n{text}\n")).collect::<String>().replace('\\', "/");
        let record = self.record.as_ref().expect("a bench with a record");
        record.check(json!({ "line": format!("{command} {}", line.join(" ")), "code": answer.code, "stdout": answer.stdout, "stderr": answer.stderr, "files": hash_of(files.as_bytes()) }));
        answer
    }

    pub fn write(&self, files: &[(&str, &str)]) {
        files.iter().for_each(|(path, text)| drop(self.dir.write(path, text)));
    }

    /// Writes files of the repo and commits them.
    pub fn commit(&self, files: &[(&str, &str)]) {
        files.iter().for_each(|(path, text)| drop(self.dir.write(&format!("repo/{path}"), text)));
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "a commit"]);
    }

    fn files(&self) -> BTreeMap<String, String> {
        fn read(root: &Path, folder: &Path, found: &mut BTreeMap<String, String>) {
            for path in fs::read_dir(folder).expect("a folder").flatten().map(|entry| entry.path()) {
                if path.ends_with(".git") || path.ends_with("turns") {
                    continue;
                }
                let name = path.strip_prefix(root).expect("below the copy").to_string_lossy().into_owned();
                if path.is_dir() {
                    found.insert(name, String::new());
                    read(root, &path, found);
                } else {
                    found.insert(name, format!("{:?}", String::from_utf8_lossy(&fs::read(&path).expect("a file"))));
                }
            }
        }
        let (root, mut found) = (self.path(""), BTreeMap::new());
        read(Path::new(&root), Path::new(&root), &mut found);
        found.insert("git status".to_string(), self.git(&["status", "--porcelain", "--untracked-files=all"]));
        found.insert("git index".to_string(), self.git(&["ls-files", "-s"]));
        found
    }
}

