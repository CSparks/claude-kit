//! The running processes: each one's id, parent and image name, and the CPU time of one. On Windows both are system calls,
//! so a caller that asks every few seconds starts no program.

#[cfg(windows)]
pub(crate) mod windows;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u32,
    pub parent: u32,
    /// The image name, `cargo.exe`.
    pub name: String,
}

/// Every process, `None` when the system does not list them.
#[cfg(windows)]
pub fn rows() -> Option<Vec<Row>> {
    windows::rows()
}

#[cfg(not(windows))]
pub fn rows() -> Option<Vec<Row>> {
    let listed = std::process::Command::new("ps").args(["-axo", "pid=,ppid=,comm="]).output().ok()?;
    let row = |line: &str| {
        let mut words = line.split_whitespace();
        let (pid, parent) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        let name = words.collect::<Vec<_>>().join(" ");
        Some(Row { pid, parent, name: name.rsplit('/').next().unwrap_or("").to_string() })
    };
    Some(String::from_utf8_lossy(&listed.stdout).lines().filter_map(row).collect())
}

/// The CPU time process `pid` has used, `None` when it is gone or closed to this user.
#[cfg(windows)]
pub fn cpu_ms(pid: u32) -> Option<u64> {
    windows::cpu_ms(pid)
}

#[cfg(not(windows))]
pub fn cpu_ms(_pid: u32) -> Option<u64> {
    None
}

/// `root` and all below it in `rows`. A process id is listed once, so a parent id given out again cannot loop.
pub fn tree_of(rows: &[Row], root: u32) -> Vec<&Row> {
    let mut found: Vec<&Row> = rows.iter().filter(|row| row.pid == root).collect();
    let mut at = 0;
    while let Some(parent) = found.get(at).map(|row| row.pid) {
        at += 1;
        for child in rows.iter().filter(|row| row.parent == parent) {
            if !found.iter().any(|seen| seen.pid == child.pid) {
                found.push(child);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_listed_under_its_parent_and_has_used_cpu() {
        let own = std::process::id();
        let listed = rows().expect("the system lists its processes");
        let me = listed.iter().find(|row| row.pid == own).expect("this process");
        let exe = std::env::current_exe().unwrap();
        assert!(exe.file_name().unwrap().to_string_lossy().starts_with(me.name.trim_end_matches(".exe")), "{me:?}");
        if cfg!(windows) {
            assert!(cpu_ms(own).is_some());
            assert_eq!(cpu_ms(u32::MAX - 3), None);
        }
    }

    #[test]
    fn a_tree_holds_every_generation_once() {
        let row = |pid, parent| Row { pid, parent, name: String::new() };
        let rows = [row(1, 3), row(2, 1), row(3, 2), row(9, 8)];
        assert_eq!(tree_of(&rows, 1).iter().map(|row| row.pid).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(tree_of(&rows, 7).is_empty());
    }
}
