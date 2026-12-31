//! A machine of its own for one test: build folders of any age, a ledger, a registry and a build budget, all in one scratch
//! folder. It can be made again at the same path with the same content and the same times.
#![allow(dead_code)]

use std::fs::{File, FileTimes};
use std::path::Path;
use std::time::{Duration, SystemTime};

use kit_base::jspath;
use kit_base::{jsjson, start, Env};
use kit_store::command::Call;
use kit_sweep::stat::{entries, join};
use serde_json::{json, Value};

pub const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n";
const OLD: &str = "0000000000000015";
const DAY_SECONDS: f64 = 86_400.0;
pub const GIB: f64 = 1_073_741_824.0;

pub struct World {
    pub base: String,
    pub env: Env,
    begun: SystemTime,
}

/// One compiled unit: its crate, the file cargo reads of its record, its hash, how old it is and when it was last read.
pub struct Unit<'a> {
    pub of_crate: &'a str,
    pub file: &'a str,
    pub hash: &'a str,
    pub days: f64,
    pub read_days: f64,
}

impl World {
    pub fn new(name: &str) -> World {
        let temp = jspath::realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
        let base = join(&temp, &format!("kit-sweep-{name}-{}", std::process::id()));
        let mut env = Env::from_process();
        for (name, place) in [("CLAUDE_KIT_SWEEP_HOME", "home"), ("CLAUDE_KIT_REGISTRY", "registry.json"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_HOOK_SERVICE_DIR", "service")] {
            env.set(name, &join(&base, place));
        }
        let world = World { base, env, begun: SystemTime::now() };
        world.empty();
        world
    }

    /// Takes everything away again.
    pub fn empty(&self) {
        let _ = std::fs::remove_dir_all(&self.base);
        for dir in ["home", "slots", "dev"] {
            std::fs::create_dir_all(join(&self.base, dir)).unwrap();
        }
    }

    /// A path in the folder that is swept.
    pub fn at(&self, path: &str) -> String {
        path.split('/').fold(join(&self.base, "dev"), |dir, part| join(&dir, part))
    }

    pub fn write(&self, path: &str, text: &str) {
        self.put(path, text.as_bytes(), 1.0);
    }

    pub fn put(&self, path: &str, bytes: &[u8], days: f64) {
        let path = self.at(path);
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        self.age(&path, days, days);
    }

    pub fn age(&self, path: &str, days: f64, read_days: f64) {
        let ago = |days: f64| self.begun - Duration::from_secs((days * DAY_SECONDS) as u64);
        let times = FileTimes::new().set_modified(ago(days)).set_accessed(ago(read_days));
        open_to_age(path).unwrap().set_times(times).unwrap();
    }

    /// Every folder at or under `path` as old as that.
    pub fn age_folders(&self, path: &str, days: f64) {
        for entry in entries(path).iter().filter(|entry| entry.is_dir && !entry.is_link) {
            self.age_folders(&join(path, &entry.name), days);
        }
        self.age(path, days, days);
    }

    /// A build folder of cargo's with one profile folder.
    pub fn build_folder(&self, dir: &str, profile: &str) {
        self.put(&format!("{dir}/CACHEDIR.TAG"), SIGNATURE.as_bytes(), 40.0);
        self.put(&format!("{dir}/{profile}/.cargo-lock"), b"", 40.0);
    }

    pub fn unit(&self, profile: &str, unit: &Unit, files: &[(&str, usize)]) {
        let Unit { of_crate, file, hash, days, read_days } = unit;
        let record = format!("{profile}/.fingerprint/{of_crate}-{hash}");
        self.put(&format!("{record}/{file}"), hash.as_bytes(), *days);
        self.age(&self.at(&format!("{record}/{file}")), *days, *read_days);
        self.put(&format!("{record}/invoked.timestamp"), b"now", *days);
        for (name, size) in files {
            self.put(&format!("{profile}/{name}"), &vec![b'x'; *size], *days);
        }
    }

    pub fn session(&self, profile: &str, name: &str, days: f64, size: usize) {
        let dir = format!("{profile}/incremental/{name}");
        self.put(&format!("{dir}/s-1-abc/dep-graph.bin"), &vec![b'x'; size], days);
        self.age_folders(&self.at(&dir), days);
    }

    pub fn a_crate(&self, name: &str) {
        self.write(&format!("{name}/Cargo.toml"), "[package]\n");
    }

    pub fn a_repository(&self, name: &str) {
        self.a_crate(name);
        self.git(name, &["init", "-q"]);
    }

    pub fn git(&self, dir: &str, args: &[&str]) {
        assert!(start::hidden("git").args(args).current_dir(self.at(dir)).stdout(std::process::Stdio::null()).status().unwrap().success(), "{args:?}");
    }

    /// A build folder with one old library and one old session, unused for `days`.
    pub fn a_lane(&self, dir: &str, days: f64) {
        self.build_folder(dir, "debug");
        let profile = format!("{dir}/debug");
        self.unit(&profile, &Unit { of_crate: "old", file: "lib-old", hash: OLD, days, read_days: days }, &[(&format!("deps/libold-{OLD}.rlib"), 1700)]);
        self.session(&profile, "old-aaaaaaaaaaaaa", days, 600);
        self.age_folders(&self.at(dir), days);
    }

    /// A junction at `from`, which needs no right a user lacks.
    #[cfg(windows)]
    pub fn link(&self, from: &str, to: &str) {
        let made = start::hidden("cmd").args(["/c", "mklink", "/J", &self.at(from), &self.at(to)]).stdout(std::process::Stdio::null()).status().unwrap();
        assert!(made.success(), "{from}");
    }

    /// The machine's limits, sizes in bytes; it deletes for real.
    pub fn limits(&self, cap: f64, more: Value) {
        let mut cfg = json!({ "mode": "enforce", "capGb": cap / GIB, "floorGb": 1.0 / GIB });
        for (key, value) in more.as_object().unwrap() {
            cfg[key] = value.clone();
        }
        std::fs::write(join(&self.base, "home/claude-kit-build-storage.json"), cfg.to_string()).unwrap();
    }

    pub fn registry(&self, text: &Value) {
        std::fs::write(join(&self.base, "registry.json"), text.to_string()).unwrap();
    }

    /// A build of this test's own process that uses a build folder.
    pub fn hold(&self, target: &str) {
        let record = json!({ "host": kit_broker::lock::hostname(), "pid": std::process::id(), "targetDir": self.at(target), "cwd": self.at(target) });
        std::fs::write(join(&self.base, "slots/slot-1"), record.to_string()).unwrap();
    }

    pub fn call(&self, words: &[&str]) -> Call {
        let args = words.iter().map(|word| word.to_string()).collect();
        Call::new(args, join(&self.base, "dev"), self.env.clone(), KIT.to_string(), 0)
    }

    /// The receipt of the sweep in this crate.
    pub fn new_side(&self, words: &[&str]) -> Value {
        let answer = kit_sweep::command::run(&self.call(words)).expect("a line of its own");
        assert_eq!(answer.code, 0, "{}", answer.stderr);
        jsjson::parse(answer.stdout.trim()).unwrap_or(Value::Null)
    }

    /// The receipt of the JavaScript one.
    pub fn old_side(&self, words: &[&str]) -> Value {
        let mut node = start::hidden("node");
        node.arg(join(KIT, "scripts/build-sweep.mjs")).args(words).current_dir(join(&self.base, "dev")).env_clear().envs(self.env.iter());
        let out = node.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        jsjson::parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap_or(Value::Null)
    }

    /// Every file and folder left, by name.
    pub fn left(&self) -> Vec<String> {
        let mut found = Vec::new();
        list(&join(&self.base, "dev"), "", &mut found);
        found.sort();
        found
    }

    /// The ledger's files with what they hold.
    pub fn ledger(&self) -> Vec<(String, Value)> {
        let dir = join(&self.base, "home/claude-kit-build-storage");
        let mut files: Vec<(String, Value)> = entries(&dir)
            .into_iter()
            .map(|entry| (entry.name.clone(), jsjson::parse(&std::fs::read_to_string(join(&dir, &entry.name)).unwrap()).unwrap()))
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        files
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn list(dir: &str, below: &str, found: &mut Vec<String>) {
    for entry in entries(dir) {
        let name = format!("{below}{}", entry.name);
        if entry.is_dir && !entry.is_link && entry.name != ".git" {
            list(&join(dir, &entry.name), &format!("{name}/"), found);
        }
        found.push(name);
    }
}

#[cfg(windows)]
pub fn open_to_age(path: &str) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const WRITE_ATTRIBUTES: u32 = 0x100;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    File::options().access_mode(WRITE_ATTRIBUTES).custom_flags(BACKUP_SEMANTICS).open(path)
}

#[cfg(not(windows))]
fn open_to_age(path: &str) -> std::io::Result<File> {
    File::open(path)
}

/// Without what the hour, the drive's other users and a file's number on the disk decide.
pub fn settled(value: &Value) -> Value {
    const OF_THE_HOUR: [&str; 7] = ["at", "free", "need", "short", "state", "oldest", "probedAt"];
    match value {
        Value::Object(map) => {
            let kept = map.iter().filter(|(key, _)| !OF_THE_HOUR.contains(&key.as_str()));
            Value::Object(
                kept.map(|(key, value)| {
                    let value = match key.as_str() {
                        "oldestDays" | "newestDays" => json!(value.as_f64().unwrap().round()),
                        "exhaustedAt" => value.is_null().into(),
                        "links" => value.as_array().unwrap().iter().map(|link| link[1].clone()).collect(),
                        _ => settled(value),
                    };
                    (key.clone(), value)
                })
                .collect(),
            )
        }
        Value::Array(items) => items.iter().map(settled).collect(),
        other => other.clone(),
    }
}
