//! Two equal repos, one for the JavaScript commands and one for the library.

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
use regex::Regex;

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

fn node(command: &str, args: &[String], cwd: &str, env: &Env) -> Answer {
    let script = format!("{KIT}/scripts/{command}.mjs");
    let done = Command::new("node").arg(script).args(args).current_dir(cwd).env_clear().envs(env.iter()).output().expect("node starts");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Answer { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code().unwrap_or(-1) }
}

fn rust(command: &str, args: &[String], cwd: &str, env: &Env) -> Answer {
    let (_, run) = COMMANDS.iter().find(|(known, _)| *known == command).expect("a known command");
    run(&Call::new(args.to_vec(), cwd.to_string(), env.clone(), KIT.to_string(), Clock::system().now_ms)).expect("it answers every line")
}

pub struct Side {
    dir: TempDir,
    env: Env,
    answers: fn(&str, &[String], &str, &Env) -> Answer,
}

impl Side {
    fn new(label: &str, answers: fn(&str, &[String], &str, &Env) -> Answer) -> Side {
        let dir = TempDir::new(label);
        fs::create_dir_all(dir.path("repo")).expect("the repo's folder");
        fs::create_dir_all(dir.path("outside")).expect("a folder beside the repo");
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_TURN_STATE", &dir.path("turns"));
        let side = Side { dir, env, answers };
        side.git(&["init", "-q", "-b", "main"]);
        side.git(&["config", "core.autocrlf", "false"]);
        side
    }

    pub fn path(&self, below: &str) -> String {
        self.dir.path(below)
    }

    fn git(&self, args: &[&str]) -> String {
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
    fn is_recorded(&self, file: &str) -> bool {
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

    fn say(&self, command: &str, line: &[&str], cwd: &str) -> Answer {
        let filled = |word: &str| word.replace("{dir}", self.path("").trim_end_matches(['/', '\\']));
        let args: Vec<String> = line.iter().map(|word| filled(word)).collect();
        let answer = (self.answers)(command, &args, &filled(cwd), &self.env);
        Answer { stdout: self.plain(&answer.stdout), stderr: self.plain(&answer.stderr), code: answer.code }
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

pub struct Sides([Side; 2]);

impl Sides {
    pub fn new(label: &str) -> Sides {
        Sides([Side::new(label, node), Side::new(label, rust)])
    }

    pub fn each(&self, act: impl Fn(&Side)) {
        self.0.iter().for_each(act);
    }

    pub fn repo(&self) -> String {
        self.0[1].path("repo")
    }

    pub fn git(&self, args: &[&str]) {
        self.each(|side| drop(side.git(args)));
    }

    pub fn write(&self, files: &[(&str, &str)]) {
        self.each(|side| files.iter().for_each(|(path, text)| drop(side.dir.write(path, text))));
    }

    /// Writes files of the repo and commits them.
    pub fn commit(&self, files: &[(&str, &str)]) {
        self.each(|side| files.iter().for_each(|(path, text)| drop(side.dir.write(&format!("repo/{path}"), text))));
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "a commit"]);
    }

    pub fn recorded(&self, file: &str) -> [bool; 2] {
        [0, 1].map(|at| self.0[at].is_recorded(file))
    }

    /// The library alone.
    pub fn say_new(&self, command: &str, line: &[&str]) -> Answer {
        self.0[1].say(command, line, "{dir}/repo")
    }

    pub fn agree(&self, command: &str, line: &[&str]) -> Answer {
        self.agree_in(command, line, "{dir}/repo")
    }

    pub fn agree_in(&self, command: &str, line: &[&str], cwd: &str) -> Answer {
        let [old, new] = [0, 1].map(|at| self.0[at].say(command, line, cwd));
        assert_eq!(new, old, "{command} {line:?}");
        let [old, new_files] = [0, 1].map(|at| self.0[at].files());
        let differs = |name: &&String| old.get(*name) != new_files.get(*name);
        let differing: Vec<_> = old.keys().chain(new_files.keys()).filter(differs).map(|name| (name, old.get(name), new_files.get(name))).collect();
        assert!(differing.is_empty(), "the files after {command} {line:?}, old and new: {differing:?}");
        new
    }
}
