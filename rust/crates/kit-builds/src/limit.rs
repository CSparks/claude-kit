//! A run's time limit counts the time its command runs, not the time its builds wait for cores. Each build of the run keeps
//! a file named by its process in the run's folder, which says whether it waits; the clock stands while every live one does.

use std::fs;
use std::path::Path;

use kit_base::stat_cache::mtime_ms;
use kit_broker::lock::pid_alive;

const WAITING: &str = "waiting";
const MS_PER_SECOND: i64 = 1000;

/// Says that process `pid` of the run waits. Without the file the run counts the time as running.
pub fn note_waiting(dir: &str, pid: u32) {
    let _ = fs::create_dir_all(dir).and_then(|()| fs::write(Path::new(dir).join(pid.to_string()), WAITING));
}

/// Since when every live build of the run waits, `None` while one runs or there is none. A file whose process is gone goes.
pub fn waiting_since(dir: &str) -> Option<i64> {
    let mut since = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let is_live = entry.file_name().to_str().and_then(|name| name.parse().ok()).is_some_and(pid_alive);
        if !is_live {
            let _ = fs::remove_file(entry.path());
            continue;
        }
        if fs::read_to_string(entry.path()).unwrap_or_default() != WAITING {
            return None;
        }
        let at = entry.metadata().map_or(0, |meta| mtime_ms(&meta) as i64);
        since = Some(since.map_or(at, |first: i64| first.min(at)));
    }
    since
}

pub struct Clock {
    limit_ms: i64,
    began: i64,
    last: i64,
    waited: i64,
}

impl Clock {
    pub fn new(limit_s: i64, now_ms: i64) -> Clock {
        Clock { limit_ms: limit_s * MS_PER_SECOND, began: now_ms, last: now_ms, waited: 0 }
    }

    /// Counts the time since the last call, as a wait when `is_waiting`; whether the run has used its limit up.
    pub fn tick(&mut self, now_ms: i64, is_waiting: bool) -> bool {
        if is_waiting {
            self.waited += now_ms - self.last;
        }
        self.last = now_ms;
        now_ms - self.began - self.waited >= self.limit_ms
    }

    pub fn waited_s(&self) -> i64 {
        (self.waited + MS_PER_SECOND / 2) / MS_PER_SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn the_wait_is_counted_apart_from_the_limit() {
        let mut clock = Clock::new(2, 0);
        assert!(!clock.tick(3500, true) && !clock.tick(4000, false));
        assert_eq!(clock.waited_s(), 4);
        assert!(clock.tick(5500, false));
    }

    #[test]
    fn a_run_waits_while_every_live_build_of_it_does() {
        let folder = Folder::new("waiting");
        let dir = format!("{}/w", folder.0);
        assert_eq!(waiting_since(&dir), None);
        note_waiting(&dir, u32::MAX - 3);
        assert_eq!(waiting_since(&dir), None, "that process does not exist");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let own = std::process::id();
        note_waiting(&dir, own);
        assert!(waiting_since(&dir).is_some_and(|since| since > 0));
        let parent = kit_base::process_table::rows().unwrap().iter().find(|row| row.pid == own).unwrap().parent;
        fs::write(Path::new(&dir).join(parent.to_string()), "running").unwrap();
        assert_eq!(waiting_since(&dir), None, "another build of the run compiles");
    }
}
