//! What the files of each project say, kept by the resident service from one question to the next.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::stored::Kept;

/// Room for a few projects, each with its framework.
const MOST_FILES: usize = 30_000;
/// A project nobody asked about for this long is dropped.
const UNUSED_MS: i64 = 60 * 60 * 1000;

pub static MEMORY: Memory = Memory::holding(MOST_FILES);

/// By the path of the file.
pub type Files = HashMap<String, Kept>;

#[derive(Default)]
struct Project {
    asked_ms: AtomicI64,
    count: AtomicUsize,
    files: Mutex<Files>,
}

pub struct Memory {
    projects: LazyLock<Mutex<HashMap<String, Arc<Project>>>>,
    most: usize,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a question about it is being answered. Asked under the lock of all projects, where every question gets its own.
fn is_in_use(project: &Arc<Project>) -> bool {
    Arc::strong_count(project) > 1
}

impl Memory {
    const fn holding(most: usize) -> Memory {
        Memory { projects: LazyLock::new(Mutex::default), most }
    }

    /// `work` on what is known of the project at `root`, empty the first time. Of several questions about one project the
    /// first does the work, and the others wait and find it done.
    pub fn with<R>(&self, root: &str, now_ms: i64, work: impl FnOnce(&mut Files) -> R) -> R {
        let project = Arc::clone(locked(&self.projects).entry(root.to_string()).or_default());
        project.asked_ms.store(now_ms, Ordering::Relaxed);
        let done = {
            let mut files = locked(&project.files);
            let done = work(&mut files);
            project.count.store(files.len(), Ordering::Relaxed);
            done
        };
        self.make_room();
        done
    }

    /// Drops the projects asked about longest ago until the rest have room.
    fn make_room(&self) {
        let mut projects = locked(&self.projects);
        while projects.values().map(|project| project.count.load(Ordering::Relaxed)).sum::<usize>() > self.most {
            let idle = projects.iter().filter(|(_, project)| !is_in_use(project));
            let Some(oldest) = idle.min_by_key(|(_, project)| project.asked_ms.load(Ordering::Relaxed)).map(|(root, _)| root.clone()) else { return };
            projects.remove(&oldest);
        }
    }

    pub fn drop_unused(&self, now_ms: i64) {
        locked(&self.projects).retain(|_, project| is_in_use(project) || now_ms - project.asked_ms.load(Ordering::Relaxed) < UNUSED_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract;
    use std::convert::Infallible;
    use std::thread;
    use std::time::Duration;

    fn fill(files: &mut Files, count: usize) {
        for at in 0..count {
            let path = format!("{at}.rs");
            let Ok((kept, _)) = Kept::now(None, None, || Ok::<_, Infallible>(String::new()), |text| extract::read(&path, text));
            files.insert(path, kept);
        }
    }

    fn known(memory: &Memory) -> Vec<String> {
        let mut roots: Vec<String> = locked(&memory.projects).keys().cloned().collect();
        roots.sort();
        roots
    }

    #[test]
    fn many_questions_about_one_project_do_its_work_once() {
        let (memory, built) = (Memory::holding(MOST_FILES), AtomicUsize::new(0));
        thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    memory.with("a", 0, |files| {
                        if files.is_empty() {
                            built.fetch_add(1, Ordering::Relaxed);
                            thread::sleep(Duration::from_millis(30));
                            fill(files, 1);
                        }
                    });
                });
            }
        });
        assert_eq!(built.into_inner(), 1);
    }

    #[test]
    fn a_project_nobody_asks_about_for_an_hour_is_dropped() {
        let memory = Memory::holding(MOST_FILES);
        memory.with("a", 0, |files| fill(files, 1));
        memory.with("b", 1, |files| fill(files, 1));
        memory.drop_unused(UNUSED_MS - 1);
        assert_eq!(known(&memory), ["a", "b"]);
        memory.with("c", 0, |_| memory.drop_unused(UNUSED_MS));
        assert_eq!(known(&memory), ["b", "c"], "one that is being asked about stays");
    }

    #[test]
    fn the_project_asked_about_longest_ago_makes_room() {
        let memory = Memory::holding(5);
        memory.with("a", 1, |files| fill(files, 2));
        memory.with("b", 2, |files| fill(files, 2));
        memory.with("a", 3, |_| {});
        memory.with("c", 4, |files| fill(files, 2));
        assert_eq!(known(&memory), ["a", "c"]);
    }
}
