//! The programs that use many cores and that no held build started. The budget counts only the builds that went through the
//! queue; a heavy program beside them takes the cores they were charged for.

use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};

use kit_base::process_table::{cpu_ms, rows, tree_of, Row};

const HEAVY_CORES: f64 = 2.0;
const SAMPLE: Duration = Duration::from_secs(1);
const MOST_PIDS: usize = 3;

struct Heavy {
    name: String,
    cores: f64,
    pids: Vec<(u32, f64)>,
}

fn times(rows: &[Row]) -> HashMap<u32, u64> {
    rows.iter().filter_map(|row| Some((row.pid, cpu_ms(row.pid)?))).collect()
}

/// The programs of `rows` by name with the cores they used, the busiest first; none started by a process of `own`.
fn heavy(rows: &[Row], used: impl Fn(u32) -> Option<f64>, own: &[u32]) -> Vec<Heavy> {
    let ours: Vec<u32> = own.iter().flat_map(|pid| tree_of(rows, *pid)).map(|row| row.pid).collect();
    let mut found: Vec<Heavy> = Vec::new();
    for row in rows.iter().filter(|row| row.pid != 0 && !ours.contains(&row.pid)) {
        let Some(cores) = used(row.pid).filter(|cores| *cores > 0.0) else { continue };
        match found.iter_mut().find(|known| known.name == row.name) {
            Some(known) => {
                known.cores += cores;
                known.pids.push((row.pid, cores));
            }
            None => found.push(Heavy { name: row.name.clone(), cores, pids: vec![(row.pid, cores)] }),
        }
    }
    found.retain(|program| program.cores >= HEAVY_CORES);
    found.sort_by(|a, b| b.cores.total_cmp(&a.cores));
    found.iter_mut().for_each(|program| program.pids.sort_by(|a, b| b.1.total_cmp(&a.1)));
    found
}

fn line(program: &Heavy) -> String {
    let pids: Vec<String> = program.pids.iter().take(MOST_PIDS).map(|(pid, _)| pid.to_string()).collect();
    let more = if program.pids.len() > MOST_PIDS { format!(" and {} more", program.pids.len() - MOST_PIDS) } else { String::new() };
    format!("  {:.1} cores  {} (pid {}{more})", program.cores, program.name, pids.join(", "))
}

/// The readout's lines, none when no such program runs. `own` is asked after the sample, so a build that started
/// meanwhile is not called outside.
pub fn lines(own: impl FnOnce() -> Vec<u32>) -> Vec<String> {
    let Some(before) = rows().map(|rows| times(&rows)) else { return Vec::new() };
    let began = Instant::now();
    thread::sleep(SAMPLE);
    let Some(now) = rows() else { return Vec::new() };
    let (after, elapsed_ms) = (times(&now), began.elapsed().as_secs_f64() * 1000.0);
    let used = |pid: u32| Some(after.get(&pid)?.saturating_sub(*before.get(&pid)?) as f64 / elapsed_ms);
    let found = heavy(&now, used, &own());
    let heading = "outside the budget, started by no build above and not counted in it; builds run below normal priority and get what these leave:";
    if found.is_empty() { Vec::new() } else { std::iter::once(heading.to_string()).chain(found.iter().map(line)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_of_one_name_are_added_up_and_a_builds_own_are_left_out() {
        let row = |pid, parent, name: &str| Row { pid, parent, name: name.to_string() };
        let rows = [row(1, 0, "cargo.exe"), row(2, 1, "rustc.exe"), row(3, 0, "game.exe"), row(4, 0, "game.exe"), row(5, 0, "calm.exe"), row(0, 0, "idle")];
        let found = heavy(&rows, |pid| Some([9.0, 1.0, 9.0, 1.0, 1.5, 0.5][pid as usize]), &[1]);
        assert_eq!(found.iter().map(line).collect::<Vec<_>>(), ["  2.5 cores  game.exe (pid 4, 3)"]);
    }
}
