//! One run over every drive.

use std::cell::OnceCell;

use kit_base::iso_time::iso_string;
use kit_broker::builds::storage_config::{read_storage_config, storage_config_path};
use serde_json::{json, Value};

use crate::drive_pass::{pass_drive, Orders, Pass};
use crate::ledger::Ledger;
use crate::machine::{now_ms, Machine};
use crate::plan::Run;
use crate::survey::Scope;

const MS_PER_DAY: f64 = 86_400_000.0;
/// The lists of the receipt, by why a folder stays.
const LISTS: [(&str, &str); 4] = [("held", "held"), ("unverified", "unverifiedDirs"), ("kept", "kept"), ("busy", "skipped")];

pub struct Wish<'a> {
    pub trigger: &'a str,
    /// Also deletes whole build folders nobody used for the machine's idle days, whatever the drive holds; nothing else ever goes
    /// for being idle.
    pub idle: bool,
    /// Looks for build folders under the roots first. A machine with no ledger always does.
    pub walk: bool,
    /// Deletes nothing: the receipt lists what would go. So does every run on a machine whose settings do not say `enforce`.
    pub dry_run: bool,
    /// Milliseconds after which nothing more is read or deleted; the ledger keeps what was read, so the next run carries on.
    pub limit_ms: f64,
    /// Judges this drive alone.
    pub drive: Option<&'a str>,
}

fn add(receipt: &mut Value, pass: Pass) {
    let mut push = |list: &str, value: Value| receipt[list].as_array_mut().expect("the receipt has its lists").push(value);
    push("drives", pass.report);
    for mut line in pass.left {
        let list = LISTS.iter().find(|(why, _)| line["why"] == *why).map_or("kept", |(_, list)| list);
        if list == "skipped" {
            line["repo"] = line["dir"].clone();
        }
        push(list, line);
    }
    for (key, more) in [("removed", pass.removed as u64), ("wholeDirs", pass.whole_dirs as u64), ("bytes", pass.bytes), ("failed", pass.failed)] {
        receipt[key] = (receipt[key].as_u64().unwrap_or(0) + more).into();
    }
}

/// The receipt; `busy` in it says that another sweep is running and this one did nothing. An error means that a path was refused
/// and the run ended there.
pub fn sweep(scope: &Scope, wish: &Wish, machine: &Machine) -> Result<Value, String> {
    let now = now_ms();
    let cfg = read_storage_config(&storage_config_path(machine.env));
    let ledger = Ledger::of(machine.env);
    let enforcing = cfg.enforce && !wish.dry_run;
    let mut receipt = json!({
        "at": iso_string(now as i64), "root": scope.roots.join(", "), "trigger": wish.trigger, "mode": if cfg.enforce { "enforce" } else { "report" },
        "dryRun": !enforcing, "buildDirs": 0, "profiles": 0, "removed": 0, "wholeDirs": 0, "bytes": 0, "failed": 0,
        "unverifiedDirs": [], "held": [], "kept": [], "skipped": [], "drives": [],
    });
    let Some(_claim) = ledger.claim() else {
        receipt["busy"] = true.into();
        return Ok(receipt);
    };
    let deadline = now + wish.limit_ms;
    // A walk gets at most half of the time, so that the drives are judged every night.
    if wish.walk || ledger.known_folders().is_empty() {
        receipt["walked"] = scope.walk(&ledger, now + wish.limit_ms / 2.0).into();
    }
    let walks = scope.walks(&ledger);
    receipt["lookedFor"] = json!({ "never": walks.never, "oldest": walks.oldest });
    let survey = scope.survey(&ledger, machine);
    receipt["buildDirs"] = survey.folders.len().into();
    receipt["profiles"] = survey.profiles.len().into();
    let run = Run { machine, ledger: &ledger, survey: &survey, look: OnceCell::new(), now, deadline, idle_since: now - cfg.idle_days * MS_PER_DAY };
    let orders = Orders { cfg: &cfg, trigger: wish.trigger, idle: wish.idle, enforcing };
    let mut drives: Vec<(&str, Vec<usize>)> = Vec::new();
    let is_meant = |id: &str| wish.drive.is_none_or(|drive| drive == id);
    for (at, profile) in survey.profiles.iter().enumerate().filter(|(_, profile)| is_meant(&profile.drive.id)) {
        match drives.iter_mut().find(|(id, _)| *id == profile.drive.id) {
            Some((_, profiles)) => profiles.push(at),
            None => drives.push((&profile.drive.id, vec![at])),
        }
    }
    for (_, profiles) in drives {
        add(&mut receipt, pass_drive(&run, profiles, &orders)?);
    }
    Ok(receipt)
}
