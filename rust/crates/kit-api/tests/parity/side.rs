//! One of the two copies: its project folder, its own machine folders, and what a command leaves there.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use regex::Regex;

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts");

/// Times differ between the two runs; what they stand in does not.
static TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d{4}-\d{2}-\d{2}(-\d{4}\b|[T ]\d{2}[:-]\d{2}([:-]\d{2}([.-]\d{3})?Z?)?)?").expect("a pattern"));

#[derive(Debug, PartialEq, Eq)]
pub struct Said {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

pub struct Side {
    root: PathBuf,
    machine: PathBuf,
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for entry in fs::read_dir(from).expect("folder").flatten() {
        let (path, to) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &to);
        } else {
            fs::copy(&path, &to).expect("copied");
        }
    }
}

impl Side {
    pub fn new(home: &Path, store: &Path) -> Side {
        let side = Side { root: home.join("project"), machine: home.join("machine") };
        copy(store, &side.root);
        fs::create_dir_all(side.machine.join("temp")).expect("folder");
        let mut projects = serde_json::json!({ "project": side.root });
        for (folder, name) in [("other", "other-game"), ("rapid-game", "rapid-game")] {
            let below = side.root.join(folder);
            if below.exists() {
                projects[name] = serde_json::json!(below);
            }
        }
        let registry = serde_json::json!({ "user": "ann", "projects": projects });
        fs::write(side.machine.join("registry.json"), registry.to_string()).expect("registry");
        side
    }

    /// The text without what is this copy's own.
    fn plain(&self, text: &str) -> String {
        let own = |path: &Path| [path.to_string_lossy().into_owned(), path.to_string_lossy().replace('\\', "/")];
        let text = own(&self.root).iter().fold(text.to_string(), |text, path| text.replace(path.as_str(), "<project>"));
        TIME.replace_all(&text, "<time>").into_owned()
    }

    fn run(&self, mut command: Command) -> Said {
        for name in ["CLAUDE_CODE_SESSION_ID", "CLAUDE_PROJECT_DIR", "CLAUDE_PLUGIN_ROOT", "KIT_USER", "CLAUDE_KIT_UNBOUNDED_AI"] {
            command.env_remove(name);
        }
        let own = |name: &str| self.machine.join(name);
        let other = self.root.join("other");
        command
            .current_dir(&self.root)
            .env("CLAUDECODE", "1")
            .env("CLAUDE_KIT_BUG_STORE", if other.exists() { &other } else { &self.root })
            .env("CLAUDE_KIT_REGISTRY", own("registry.json"))
            .env("CLAUDE_KIT_DB", own("cache/items.db"))
            .env("CLAUDE_KIT_CACHE_DIR", own("cache"))
            .env("CLAUDE_KIT_HOOK_SERVICE_DIR", own("service"))
            .env("TEMP", own("temp"))
            .env("TMP", own("temp"))
            .env("TMPDIR", own("temp"));
        let done = command.output().expect("started");
        let text = |bytes: &[u8]| self.plain(&String::from_utf8_lossy(bytes));
        Said { stdout: text(&done.stdout), stderr: text(&done.stderr), code: done.status.code() }
    }

    pub fn node(&self, line: &[String]) -> Said {
        let mut command = Command::new("node");
        command.arg(Path::new(SCRIPTS).join(format!("{}.mjs", line[0]))).args(&line[1..]);
        self.run(command)
    }

    pub fn rust(&self, line: &[String]) -> Said {
        let mut command = Command::new(PROGRAM);
        command.args(line);
        self.run(command)
    }

    /// Every file of the project by its path.
    pub fn files(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).expect("folder").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let name = self.plain(&path.to_string_lossy());
                let text = self.plain(&String::from_utf8_lossy(&fs::read(&path).expect("file")));
                out.entry(name).or_insert_with(String::new).push_str(&text);
            }
        }
        out
    }
}

/// The files only one copy holds, and the first line in which the others differ.
pub fn differing(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Vec<String> {
    let first = |a: &str, b: &str| {
        let at = a.split('\n').zip(b.split('\n')).position(|(a, b)| a != b);
        let line = |text: &str| at.and_then(|at| text.split('\n').nth(at)).map_or_else(|| "(it ends)".to_string(), |line| format!("{line:?}"));
        format!("line {}\n    node {}\n    rust {}", at.map_or(0, |at| at + 1), line(a), line(b))
    };
    let names: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .filter_map(|name| match (old.get(name), new.get(name)) {
            (Some(a), Some(b)) if a == b => None,
            (Some(a), Some(b)) => Some(format!("{name}: {}", first(a, b))),
            (Some(_), None) => Some(format!("{name}: only Node wrote it")),
            _ => Some(format!("{name}: only Rust wrote it")),
        })
        .collect()
}
