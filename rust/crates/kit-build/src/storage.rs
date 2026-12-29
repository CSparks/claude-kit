//! A build never fills a drive (scripts/build-sweep/shim-gate.mjs). A build that starts under its drive's floor is the other
//! runner's, which clears old output first. This one watches the drive while it builds and has the output measured after it.
//! A fault in here is said once and stops no build.

use std::cell::Cell;
use std::path::Path;

use kit_base::detached::spawn_in;
use kit_base::excluded_trees::{excluded_root, excluded_roots};
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::builds::drives::{drive_of, Drive};
use kit_broker::builds::receipt::gb;
use kit_broker::builds::storage_config::{limits_for, read_storage_config, storage_config_path};
use kit_store::registry::{read_registry, registry_path};
use serde_json::json;

use crate::entry::Kit;

const CLEAR_AGAIN_MS: i64 = 300_000;
/// A running build is stopped at this share of the floor.
const STOP_SHARE: f64 = 0.25;

/// The folder a build writes into: its drive is the one that fills up.
pub fn profile_folder(args: &[String], target_dir: &str, cwd: &str) -> String {
    let own: Vec<&str> = args.iter().map(String::as_str).take_while(|arg| *arg != "--").collect();
    let value = |flag: &str| {
        let at = own.iter().position(|arg| *arg == flag || arg.strip_prefix(flag).is_some_and(|rest| rest.starts_with('=')))?;
        if own[at] == flag { own.get(at + 1).copied() } else { own[at].get(flag.len() + 1..) }
    };
    let profile = match value("--profile").unwrap_or("") {
        _ if own.contains(&"--release") || own.contains(&"-r") => "release",
        "" | "dev" | "test" => "debug",
        "bench" => "release",
        named => named,
    };
    let target = if target_dir.is_empty() { jspath::join(Style::native(), &[cwd, "target"]) } else { target_dir.to_string() };
    jspath::join(Style::native(), &[&target, value("--target").unwrap_or(""), profile])
}

struct Room {
    drive: Drive,
    floor: f64,
    start_free: f64,
    enforce: bool,
}

pub struct Storage<'a> {
    env: &'a Env,
    kit: &'a Kit,
    cwd: &'a str,
    target_dir: &'a str,
    folder: String,
    is_off: bool,
    cleared_ms: Cell<Option<i64>>,
    warned: Cell<bool>,
}

impl<'a> Storage<'a> {
    pub fn new(args: &[String], target_dir: &'a str, cwd: &'a str, env: &'a Env, kit: &'a Kit) -> Storage<'a> {
        let private = env.non_empty("CLAUDE_KIT_BUILD_SLOT_DIR").is_some() && env.non_empty("CLAUDE_KIT_SWEEP_HOME").is_none();
        let roots = excluded_roots(&json!({ "excluded": read_registry(&registry_path(env)).excluded }));
        Storage {
            env,
            kit,
            cwd,
            target_dir,
            folder: profile_folder(args, target_dir, cwd),
            is_off: private || excluded_root(cwd, &roots, cwd).is_some(),
            cleared_ms: Cell::new(None),
            warned: Cell::new(false),
        }
    }

    /// The drive the build writes to, with its limits.
    fn room(&self) -> Option<Room> {
        if self.is_off {
            return None;
        }
        let cfg = read_storage_config(&storage_config_path(self.env));
        let drive = drive_of(self.cwd, &self.folder)?;
        let limits = limits_for(&drive.id, drive.total, &cfg);
        Some(Room { drive, floor: limits.floor, start_free: limits.start_free, enforce: cfg.enforce })
    }

    /// The drive with its limits when it is under its floor.
    fn short(&self) -> Option<Room> {
        self.room().filter(|room| room.drive.free < room.floor)
    }

    pub fn is_short(&self) -> bool {
        self.short().is_some()
    }

    fn sweep(&self, args: &[&str]) {
        let script = jspath::join(Style::native(), &[&self.kit.root, "scripts", "build-sweep.mjs"]);
        if let Ok(child) = spawn_in(self.cwd, &self.kit.node, &[&[script.as_str()], args].concat(), self.env) {
            crate::priority::lower(&child, crate::priority::Level::BelowNormal);
        }
    }

    /// Why the running build must stop: a full drive fails every program on it. Under the level a clearing starts at it
    /// starts one.
    pub fn poll(&self, now_ms: i64) -> Option<String> {
        let room = self.room()?;
        if room.drive.free >= if room.enforce { room.start_free } else { room.floor } {
            return None;
        }
        let Room { drive, floor, enforce, .. } = room;
        if !enforce {
            if !self.warned.replace(true) {
                eprintln!("[build-storage] warning: drive {} has {} GB free, under its floor of {} GB while this build runs", drive.id, gb(drive.free), gb(floor));
            }
            return None;
        }
        if drive.free < floor * STOP_SHARE {
            return Some(format!("stopped the build: drive {} has only {} GB free, and a full drive fails every program on it", drive.id, gb(drive.free)));
        }
        if self.cleared_ms.get().is_none_or(|at| now_ms - at >= CLEAR_AGAIN_MS) {
            self.cleared_ms.set(Some(now_ms));
            self.sweep(&["--check"]);
        }
        None
    }

    /// Has the folder measured by a process of its own, and never waits for it.
    pub fn after_build(&self) {
        if !self.is_off && Path::new(&self.folder).exists() {
            let target = if self.target_dir.is_empty() { jspath::join(Style::native(), &[self.cwd, "target"]) } else { self.target_dir.to_string() };
            self.sweep(&["--after-build", &target]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_build_starts_a_clearing_before_the_floor() {
        let home = std::env::temp_dir().join(format!("kit-build-storage-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let dir = home.to_string_lossy().into_owned();
        let env = Env::from_pairs([("CLAUDE_KIT_SWEEP_HOME", dir.as_str())]);
        // No node program: the clearing that starts is noted and runs nothing.
        let kit = Kit { root: dir.clone(), node: String::new() };
        let cleared = |config: &str| {
            std::fs::write(home.join("claude-kit-build-storage.json"), config).unwrap();
            let storage = Storage::new(&["build".to_string()], "", &dir, &env, &kit);
            assert_eq!(storage.poll(1), None);
            storage.cleared_ms.get()
        };
        assert_eq!(cleared(r#"{"mode":"enforce","floorGb":0.000001,"startGb":1000000000}"#), Some(1), "above the floor, under the start level");
        assert_eq!(cleared(r#"{"mode":"enforce","floorGb":0.000001}"#), None, "room to spare");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
