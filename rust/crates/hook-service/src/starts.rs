//! The one place a service process is started from, and the limit on it: however services, clients and commands ask for one,
//! this machine starts a few in a minute and a few more in an hour. Each start takes a numbered file, which one asker gets.

use std::fs::{self, OpenOptions};
use std::io;
use std::process::Child;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kit_base::detached::spawn_watched;
use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::lease::Place;

struct Limit {
    name: &'static str,
    window: Duration,
    most: u32,
}

const LIMITS: [Limit; 2] =
    [Limit { name: "minute", window: Duration::from_secs(60), most: 5 }, Limit { name: "hour", window: Duration::from_secs(60 * 60), most: 12 }];

impl Limit {
    /// Takes one start of the window `now` lies in. What cannot be counted is not started.
    fn take(&self, dir: &str, now: Duration) -> Result<(), String> {
        let current = format!("{}-{}-", self.name, now.as_secs() / self.window.as_secs());
        let names = fs::read_dir(dir).map_err(|error| format!("no start can be counted in {dir}: {error}"))?;
        for name in names.flatten().filter_map(|entry| entry.file_name().into_string().ok()) {
            if name.starts_with(self.name) && !name.starts_with(&current) {
                let _ = fs::remove_file(jspath::join(Style::native(), &[dir, &name]));
            }
        }
        let is_free = |number: u32| OpenOptions::new().write(true).create_new(true).open(jspath::join(Style::native(), &[dir, &format!("{current}{number}")])).is_ok();
        (0..self.most).any(is_free).then_some(()).ok_or_else(|| {
            format!("it was started {} times within this {} on this machine, so none is started before the next. If it repeats, report it as a kit bug", self.most, self.name)
        })
    }
}

fn may_start(dir: &str, now: Duration) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    LIMITS.iter().try_for_each(|limit| limit.take(dir, now))
}

/// Runs `program` for the kit folder `root` in the background, unless too many were started lately.
pub fn begin(place: &Place, program: &str, root: &str, more: &[&str], env: &Env) -> io::Result<Child> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    may_start(&place.starts(), now).map_err(io::Error::other)?;
    spawn_watched(program, root, more, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use std::thread;

    const NOON: Duration = Duration::from_secs(1_800_000_000);

    #[test]
    fn a_minute_and_an_hour_have_so_many_starts_for_everyone_together() {
        let dir = TempDir::new("starts");
        let at = |now: Duration| {
            let allowed = thread::scope(|scope| {
                let askers = [(); 8].map(|()| scope.spawn(|| (0..5).filter(|_| may_start(&dir.path("starts"), now).is_ok()).count()));
                askers.map(|asker| asker.join().unwrap())
            });
            allowed.iter().sum::<usize>()
        };
        assert_eq!([at(NOON), at(NOON), at(NOON + Duration::from_secs(60)), at(NOON + Duration::from_secs(120)), at(NOON + Duration::from_secs(180))], [5, 0, 5, 2, 0]);
        assert_eq!(at(NOON + Duration::from_secs(3600)), 5, "the next hour starts anew");
        assert!(may_start(&dir.path("starts"), NOON + Duration::from_secs(3600)).unwrap_err().starts_with("it was started 5 times within this minute"));
    }

    /// `git` stands in for a service that ends as soon as it runs. At most ten of them, one after the other.
    #[test]
    fn a_service_that_always_dies_is_not_started_without_end() {
        let dir = TempDir::new("dies");
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_HOOK_SERVICE_DIR", &dir.path("lease"));
        let tried = || crate::start::swap(&dir.path("."), Some("git"), &env).unwrap_err();
        let answers: Vec<String> = (0..12).map(|_| tried()).collect();
        let ran = answers.iter().filter(|why| why.contains("ended")).count();
        assert!((5..=10).contains(&ran) && answers[11].contains("it was started"), "{answers:?}");
    }
}
