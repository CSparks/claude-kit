//! `builds` alone: the budget, each build that holds cores, each one that waits and why, and the crates that do not compile.

use std::io;

use hook_file_rules::broken_crates::{broken_lines, Markers};
use kit_base::Env;
use kit_broker::slots::iso_time::date_parse;
use kit_build::machine::Machine;
use serde_json::Value;

use crate::{audit, folders, now_ms, outside};

const MS_PER_SECOND: i64 = 1000;

pub fn broken(env: &Env) -> String {
    let now = now_ms();
    broken_lines(&Markers::of(env).read(now), now).join("\n")
}

fn held_folder(holder: &Value) -> String {
    let age = holder["ts"].as_str().and_then(date_parse).map_or(0, |since| (now_ms() - since + MS_PER_SECOND / 2) / MS_PER_SECOND);
    format!("build folder {} held by run {} (pid {}, {}s)", holder["dir"].as_str().unwrap_or(""), holder["run"].as_str().unwrap_or(""), holder["pid"], age.max(0))
}

fn pids(holds: &[Value]) -> impl Iterator<Item = u32> + '_ {
    holds.iter().filter_map(|hold| hold["pid"].as_u64()?.try_into().ok())
}

pub fn text(cwd: &str, env: &Env, is_audit: bool) -> io::Result<String> {
    let machine = Machine::new(env, cwd)?;
    let seen = machine.look()?;
    let mut lines = vec![seen.readout()];
    if !seen.holds.is_empty() || !seen.tickets.is_empty() {
        lines.extend(outside::lines(|| {
            let later = machine.holds().unwrap_or_default();
            pids(&seen.holds).chain(pids(&later)).collect()
        }));
    }
    lines.extend(folders::holders(env).iter().map(held_folder));
    lines.push(broken(env));
    if is_audit {
        lines.push(format!("\n{}", audit::text(seen.limits.budget, env)));
    }
    Ok(lines.join("\n"))
}
