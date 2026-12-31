//! A build never fills a drive (scripts/build-sweep/shim-gate.mjs). Under the drive's floor old output is cleared first, and a
//! build that still has no room is not started; one that runs is watched, and its output is measured after it. A fault in here
//! is said once and stops no build.

use std::cell::Cell;
use std::path::Path;

use kit_base::detached::spawn_in;
use kit_base::excluded_trees::{excluded_root, excluded_roots};
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::builds::drives::{drive_of, Drive};
use kit_broker::builds::ledger::all_measures;
use kit_broker::builds::receipt::gb;
use kit_broker::builds::status::{drive_status, output_line};
use kit_broker::builds::storage_config::{limits_for, read_storage_config, storage_config_path};
use kit_service_link::command::{ask, Served, SWEEP};
use kit_store::command::Call;
use kit_store::registry::{read_registry, registry_path};
use kit_sweep::command::clear_drive;
use serde_json::json;

use crate::entry::Kit;
use crate::machine::now_ms;

const CLEAR_AGAIN_MS: i64 = 300_000;

/// The folder a build writes into: its drive is the one that fills up.
pub fn profile_folder(args: &[String], target_dir: &str, cwd: &str) -> String {
    let own: Vec<&str> = args.iter().map(String::as_str).take_while(|arg| *arg != "--").collect();
    let value = |flag: &str| {
        let at = own.iter().position(|arg| *arg == flag || arg.strip_prefix(flag).is_some_and(|rest| rest.starts_with('=')))?;
        if own[at] == flag { own.get(at + 1).copied() } else { own[at].get(flag.len() + 1..) }
    };
    let profile = match value("--profile").unwrap_or("") {
        _ if own.contains(&"--release") || own.contains(&"-r") => "release",
        "" if matches!(crate::command::subcommand(args), "bench" | "install") && !own.contains(&"--debug") => "release",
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
    stop_at: f64,
    enforce: bool,
}

impl Room {
    fn short(&self) -> String {
        format!("drive {} has {} GB free, under its floor of {} GB", self.drive.id, gb(self.drive.free), gb(self.floor))
    }
}

pub struct Storage<'a> {
    env: &'a Env,
    kit: &'a Kit,
    /// This program, `None` when its file is not known.
    program: Option<String>,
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
            program: std::env::current_exe().ok().map(|program| program.to_string_lossy().into_owned()),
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
        Some(Room { drive, floor: limits.floor, start_free: limits.start_free, stop_at: limits.stop_at, enforce: cfg.enforce })
    }

    /// What the drive holds beside its free space.
    fn holding(&self, drive: &str) -> String {
        let cfg = read_storage_config(&storage_config_path(self.env));
        let told = drive_status(&all_measures(self.env), &cfg, self.cwd).into_iter().find(|status| status.drive.id == drive).map(|status| {
            let rest = (status.drive.total - status.drive.free - status.output).max(0.0);
            format!("build output there: {}; everything else: {} GB", output_line(&status), gb(rest))
        });
        told.unwrap_or_else(|| "no build output is measured on it".to_string())
    }

    /// Clears the least recently used output of a drive under its floor. The reason not to start when that was not enough.
    /// Between the floor and the level a clearing starts at, one starts beside the build, which does not wait for it.
    pub fn make_room(&self) -> Option<String> {
        let room = self.room().filter(|room| room.drive.free < room.start_free)?;
        if room.drive.free >= room.floor {
            if room.enforce {
                self.cleared_ms.set(Some(now_ms()));
                self.sweep(&["--check"]);
            }
            return None;
        }
        if !room.enforce {
            eprintln!("[build-storage] warning: {}. {}", room.short(), self.holding(&room.drive.id));
            return None;
        }
        eprintln!("[build-storage] {}; clearing the least recently used build output first", room.short());
        if let Err(why) = clear_drive(&self.call(&[]), &room.drive.id) {
            eprintln!("[build-storage] the storage check failed, the build goes on: {why}");
            return None;
        }
        let now = self.room().filter(|room| room.drive.free < room.floor)?;
        Some(format!("not started: {} after clearing old build output. {}", now.short(), self.holding(&now.drive.id)))
    }

    fn call(&self, args: &[&str]) -> Call {
        let words = args.iter().map(|arg| arg.to_string()).collect();
        Call::new(words, self.cwd.to_string(), self.env.clone(), self.kit.root.clone(), now_ms())
    }

    /// Asks the service, which answers at once and sweeps by itself; without one this program sweeps as one of its own.
    fn sweep(&self, args: &[&str]) {
        if matches!(ask(SWEEP, &self.call(args)), Served::Answered(_)) {
            return;
        }
        let Some(program) = &self.program else { return };
        if let Ok(child) = spawn_in(self.cwd, program, &[&["--kit", &self.kit.root, crate::entry::SWEEP], args].concat(), self.env) {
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
        let Room { drive, floor, stop_at, enforce, .. } = room;
        if !enforce {
            if !self.warned.replace(true) {
                eprintln!("[build-storage] warning: drive {} has {} GB free, under its floor of {} GB while this build runs", drive.id, gb(drive.free), gb(floor));
            }
            return None;
        }
        if drive.free < stop_at {
            return Some(format!("stopped the build: drive {} has only {} GB free, and a full drive fails every program on it", drive.id, gb(drive.free)));
        }
        if self.cleared_ms.get().is_none_or(|at| now_ms - at >= CLEAR_AGAIN_MS) {
            self.cleared_ms.set(Some(now_ms));
            self.sweep(&["--check"]);
        }
        None
    }

    /// Has the folder measured, and never waits for it.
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
    fn release_commands_check_their_actual_profile() {
        for (line, profile) in [("bench", "release"), ("bench --profile dev", "debug"), ("install", "release"),
            ("install --debug", "debug"), ("build", "debug"), ("+nightly bench --profile fast", "fast")] {
            let args = line.split_whitespace().map(str::to_string).collect::<Vec<_>>();
            assert_eq!(Path::new(&profile_folder(&args, "out", ".")).file_name().unwrap(), profile, "{line}");
        }
    }

    #[test]
    fn a_running_build_starts_a_clearing_before_the_floor() {
        let home = std::env::temp_dir().join(format!("kit-build-storage-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let dir = home.to_string_lossy().into_owned();
        let env = Env::from_pairs([("CLAUDE_KIT_SWEEP_HOME", dir.as_str())]);
        // No service and no program: the clearing that starts is noted and runs nothing.
        let kit = Kit { root: dir.clone(), node: String::new() };
        let cleared = |config: &str| {
            std::fs::write(home.join("claude-kit-build-storage.json"), config).unwrap();
            let storage = Storage { program: None, ..Storage::new(&["build".to_string()], "", &dir, &env, &kit) };
            assert_eq!(storage.poll(1), None);
            storage.cleared_ms.get()
        };
        assert_eq!(cleared(r#"{"mode":"enforce","floorGb":0.000001,"startGb":1000000000}"#), Some(1), "above the floor, under the start level");
        assert_eq!(cleared(r#"{"mode":"enforce","floorGb":0.000001}"#), None, "room to spare");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
