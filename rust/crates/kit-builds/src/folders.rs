//! Runs that call `cmake --build` on one folder take turns, whoever starts them: two at once fail on each other's locked
//! files. A folder's queue lies in the machine's build slot folder: one ticket for each waiting run, in arrival order, and
//! a `holder` file that the oldest live ticket creates.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_broker::lock::pid_alive;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::build_slot_store::still_being_written;
use kit_broker::slots::iso_time::iso_string;
use kit_build::machine::now_ms;
use kit_shell::command_lead::{command_name, lead_index, WalkOptions};
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::{segments, shell_args, to_path};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Value};

use crate::record::join;

const SHELL: &str = "bash";
const SHELLS: [&str; 8] = ["bash", "sh", "zsh", "dash", "cmd", "pwsh", "powershell", "eval"];
const WRAP_DEPTH: usize = 4;
const KEY_LENGTH: usize = 16;
const HOLDER: &str = "holder";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    key: String,
    pub dir: String,
}

fn folder(path: &str) -> Folder {
    let real = jspath::realpath(path).unwrap_or_else(|| path.to_string());
    let dir = real.replace('\\', "/").trim_end_matches('/').to_string();
    Folder { key: if cfg!(windows) { dir.to_lowercase() } else { dir.clone() }, dir }
}

/// The folder one `cmake --build` writes: the one it names, or for a preset the source folder and that preset.
fn built_by(args: &[String], cwd: &str, env: &Env) -> Option<Folder> {
    let at = args.iter().position(|arg| arg == "--build")?;
    if let Some(named) = args.get(at + 1).filter(|word| !word.starts_with('-')) {
        return Some(folder(&jspath::resolve(Style::native(), cwd, &[&to_path(named, env)])));
    }
    let joined = args.iter().find_map(|arg| arg.strip_prefix("--preset="));
    let apart = || args.iter().position(|arg| arg == "--preset").and_then(|at| args.get(at + 1)).map(String::as_str);
    let preset = joined.or_else(apart).unwrap_or("");
    let source = folder(cwd);
    Some(Folder { key: format!("{}::{preset}", source.key), dir: format!("{} (preset {preset})", source.dir) })
}

fn walk(command: &str, start: &str, depth: usize, env: &Env, found: &mut Vec<Folder>) {
    for (index, part) in segments(command, SHELL).parts.iter().enumerate() {
        let words = shell_args(&part.text);
        let cwd = command_cwd(command, start, Some(index), SHELL, env);
        let leads = |is: &dyn Fn(&str) -> bool| lead_index(&words, |name, _| is(&name.to_lowercase()), &WalkOptions::default());
        if let Some(cmake) = leads(&|name| name == "cmake") {
            let built = built_by(&words[cmake + 1..], &cwd, env).filter(|built| !found.iter().any(|known| known.key == built.key));
            found.extend(built);
        } else if let Some(shell) = leads(&|name| SHELLS.contains(&command_name(name).as_str())).filter(|_| depth < WRAP_DEPTH) {
            for word in words[shell + 1..].iter().filter(|word| word.contains(jstext::is_space)) {
                walk(word, &cwd, depth + 1, env, found);
            }
        }
    }
}

/// The folders the command's `cmake --build` calls write, in the one order every run takes them in.
pub fn built_folders(command: &str, cwd: &str, env: &Env) -> Vec<Folder> {
    let mut found = Vec::new();
    walk(command, cwd, 0, env, &mut found);
    found.sort_by(|a, b| a.key.cmp(&b.key));
    found
}

fn root_of(env: &Env) -> String {
    join(&[&slot_dir(env), "folders"])
}

fn names(dir: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn read(file: &str) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// The record of a live owner; what a dead one left is removed. One still being written stands for a live one.
fn live(file: &str) -> Option<Value> {
    match read(file) {
        Some(record) if record["pid"].as_i64().is_some_and(pid_alive) => return Some(record),
        None if still_being_written(file, now_ms()) => return Some(json!({})),
        _ => {}
    }
    let _ = fs::remove_file(file);
    None
}

/// A run's place in the queues of the folders it writes. Letting it go frees them.
pub struct Queue {
    ticket: String,
    record: Value,
    folders: Vec<(Folder, String)>,
    held: Vec<String>,
}

/// A folder another run holds.
pub struct Blocked {
    pub dir: String,
    pub holder: Value,
}

impl Queue {
    pub fn join(folders: Vec<Folder>, run: &str, command: &str, env: &Env) -> std::io::Result<Queue> {
        let now = now_ms();
        let pid = std::process::id();
        let root = root_of(env);
        let place = |folder: Folder| {
            let path = join(&[&root, &hash_of(folder.key.as_bytes())[..KEY_LENGTH]]);
            (folder, path)
        };
        let queue = Queue {
            ticket: format!("{now:015}-{pid}-{run}"),
            record: json!({ "pid": pid, "run": run, "command": command, "ts": iso_string(now) }),
            folders: folders.into_iter().map(place).collect(),
            held: Vec::new(),
        };
        for (folder, path) in &queue.folders {
            fs::create_dir_all(path)?;
            let staging = join(&[path, &format!("staging-{}", queue.ticket)]);
            fs::write(&staging, queue.text(folder))?;
            fs::rename(&staging, join(&[path, &queue.ticket]))?;
        }
        Ok(queue)
    }

    fn text(&self, folder: &Folder) -> String {
        let mut record = self.record.clone();
        record["dir"] = Value::from(folder.dir.as_str());
        record.to_string()
    }

    fn take_one(&self, folder: &Folder, path: &str) -> std::io::Result<Result<String, Value>> {
        let file = join(&[path, HOLDER]);
        let ahead = names(path).into_iter().filter(|name| name.starts_with(|c: char| c.is_ascii_digit()) && *name < self.ticket);
        let holder = live(&file).or_else(|| ahead.into_iter().find_map(|name| live(&join(&[path, &name]))));
        if let Some(holder) = holder {
            return Ok(Err(holder));
        }
        match OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut made) => made.write_all(self.text(folder).as_bytes()).map(|()| Ok(file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(Err(read(&file).unwrap_or_else(|| json!({})))),
            Err(error) => Err(error),
        }
    }

    fn drop_held(&mut self) {
        for file in self.held.drain(..) {
            let _ = fs::remove_file(file);
        }
    }

    /// Takes every folder or none: a run never holds one while it waits for another.
    pub fn take(&mut self) -> std::io::Result<Option<Blocked>> {
        for (folder, path) in self.folders.clone() {
            match self.take_one(&folder, &path)? {
                Ok(file) => self.held.push(file),
                Err(holder) => {
                    self.drop_held();
                    return Ok(Some(Blocked { dir: folder.dir, holder }));
                }
            }
        }
        self.leave_line();
        Ok(None)
    }

    fn leave_line(&self) {
        for (_, path) in &self.folders {
            let _ = fs::remove_file(join(&[path, &self.ticket]));
        }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.leave_line();
        self.drop_held();
    }
}

/// The folders held by a live run, `{ dir, run, pid, ts }` each.
pub fn holders(env: &Env) -> Vec<Value> {
    let root = root_of(env);
    let of = |key: String| {
        let file = join(&[&root, &key, HOLDER]);
        fs::exists(&file).unwrap_or(false).then(|| live(&file)).flatten()
    };
    names(&root).into_iter().filter_map(of).filter(|holder| holder["pid"].is_number()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder as Temp;

    #[test]
    fn the_folders_of_every_cmake_build_in_a_command_are_found() {
        let temp = Temp::new("cmake");
        let env = Env::from_process();
        let dirs = |command: &str| built_folders(command, &temp.0, &env).into_iter().map(|folder| folder.dir).collect::<Vec<_>>();
        fs::create_dir_all(join(&[&temp.0, "sub"])).unwrap();
        let here = temp.0.replace('\\', "/");
        let real = jspath::realpath(&temp.0).unwrap().replace('\\', "/");
        assert_eq!(dirs("cmake --build out && cd sub && cmake --build ../out2 -j 4 | tail"), [format!("{here}/out"), format!("{here}/out2")]);
        assert_eq!(dirs("bash -c 'cmake --build out'"), [format!("{here}/out")]);
        assert_eq!(dirs("cmake --build --preset release"), [format!("{real} (preset release)")]);
        assert!(dirs("cmake -S . -B out; echo cmake --build out").is_empty());
    }

    #[test]
    fn a_second_run_waits_until_the_first_lets_the_folder_go() {
        let temp = Temp::new("turns");
        let env = Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", temp.0.as_str())]);
        let folders = |command: &str| built_folders(command, &temp.0, &env);
        let mut first = Queue::join(folders("cmake --build a"), "run-1", "first", &env).unwrap();
        assert!(first.take().unwrap().is_none());
        let mut second = Queue::join(folders("cmake --build a; cmake --build b"), "run-2", "second", &env).unwrap();
        let blocked = second.take().unwrap().expect("held");
        assert!(blocked.dir.ends_with("/a") && blocked.holder["run"] == "run-1");
        assert_eq!(holders(&env).len(), 1);
        drop(first);
        assert!(second.take().unwrap().is_none());
        assert_eq!(holders(&env).len(), 2);
        drop(second);
        assert!(holders(&env).is_empty());
    }
}
