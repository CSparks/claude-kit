//! The cargo `-j` the broker passes (scripts/broker/jobs.mjs).

use serde_json::Value;

use crate::js_value;

pub const JOB_MEM_GIB: u64 = 4;
const GIB: u64 = 1 << 30;

/// The cores of the build budget and the machine's memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Machine {
    pub cores: f64,
    pub mem_bytes: u64,
}

pub fn auto_jobs(machine: Machine) -> f64 {
    let fed = machine.mem_bytes / (JOB_MEM_GIB * GIB);
    machine.cores.min(fed as f64).max(1.0)
}

/// `value` is the configured `parallelism.jobs`: a number pins it (never above the budget), else `auto`.
pub fn resolve_jobs(value: Option<&Value>, machine: Machine) -> f64 {
    let n = js_value::number(value);
    let auto = matches!(value, Some(Value::String(s)) if s == "auto");
    if !js_value::nullish(value) && !auto && n.is_finite() && n >= 1.0 {
        return n.floor().min(machine.cores);
    }
    auto_jobs(machine)
}

#[cfg(windows)]
pub fn total_mem_bytes() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: the struct is plain data and `dwLength` names its size, as the call requires.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) == 0 {
            return 0;
        }
        status.ullTotalPhys
    }
}

#[cfg(unix)]
pub fn total_mem_bytes() -> u64 {
    // SAFETY: sysconf reads a system constant and takes no pointer.
    let (pages, size) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
    u64::try_from(pages).unwrap_or(0) * u64::try_from(size).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn machine(cores: f64, gib: u64) -> Machine {
        Machine { cores, mem_bytes: gib * GIB }
    }

    #[test]
    fn auto_takes_the_cores_the_memory_feeds() {
        assert_eq!(auto_jobs(machine(30.0, 64)), 16.0);
        assert_eq!(auto_jobs(machine(8.0, 64)), 8.0);
        assert_eq!(auto_jobs(machine(8.0, 2)), 1.0);
    }

    #[test]
    fn a_number_pins_within_the_budget_and_anything_else_is_auto() {
        let m = machine(16.0, 64);
        assert_eq!(resolve_jobs(Some(&json!(4.9)), m), 4.0);
        assert_eq!(resolve_jobs(Some(&json!("40")), m), 16.0);
        for value in [None, Some(json!(null)), Some(json!("auto")), Some(json!(0)), Some(json!("x"))] {
            assert_eq!(resolve_jobs(value.as_ref(), m), 16.0);
        }
        assert_eq!(resolve_jobs(Some(&json!(true)), m), 1.0);
    }

    #[test]
    fn the_machine_reports_memory() {
        assert!(total_mem_bytes() > GIB);
    }
}
