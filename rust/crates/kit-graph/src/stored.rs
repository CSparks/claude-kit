//! What the files of a repo say, kept on disk beside the search index, so that a new process does not read them all again. A
//! kept file stands while its time and size are the same, or else while its text is.

use std::fs;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kit_base::file_memo::Stamp;
use kit_base::jspath::{dirname, join, Style};
use kit_base::{local_files, whole_write, Env};
use kit_q::index::parallel;
use kit_q::index::roots::{cache_dir, has_own_cache_dir, index_key, is_temporary};
use kit_store::tickets::tool_text::hash_of;
use serde::{Deserialize, Serialize};

use crate::extract::File;
use crate::memory::Files;

const FOLDER: &str = "graph";
const ENDING: &str = ".jsonl";
/// Fewer newly read files than this are not worth writing all of them.
const LEAST_NEW: usize = 50;
/// A file written this recently can be written again and keep its time and size.
const SETTLED: Duration = Duration::from_secs(2);
/// The code that reads a file: what another one kept is not used.
static READ_BY: LazyLock<String> = LazyLock::new(|| {
    let code = [
        include_str!("extract.rs"),
        include_str!("precise.rs"),
        include_str!("rust_paths.rs"),
        include_str!("../Cargo.toml"),
        include_str!("../../hook-file-rules/src/code_graph_families.rs"),
    ];
    hash_of(code.concat().as_bytes())
});

/// The first line of a kept repo.
#[derive(Serialize, Deserialize, PartialEq)]
struct Head {
    read_by: String,
    root: String,
}

/// One file, and what tells whether it is still the same.
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
    pub file: File,
    /// Of its text.
    mark: String,
    /// When it was written, in nanoseconds, and its size. `None` when that was too recent to tell.
    stamp: Option<(u64, u64)>,
}

/// Whether a file with this stamp has had time to get another one by its next change.
pub fn is_settled(stamp: &Stamp) -> bool {
    SystemTime::now().duration_since(stamp.0).is_ok_and(|age| age >= SETTLED)
}

fn told((time, size): Stamp) -> Option<(u64, u64)> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    Some((u64::try_from(since.as_nanos()).ok()?, size))
}

impl Kept {
    /// A file as it is now: what is `known` of it where that still stands, and else what `parse` finds in the text that
    /// `read` gives. `stamp` was taken before. True for a file that was read.
    pub fn now<E>(known: Option<&Kept>, stamp: Option<Stamp>, read: impl FnOnce() -> Result<String, E>, parse: impl FnOnce(&str) -> File) -> Result<(Kept, bool), E> {
        let stamp = stamp.filter(is_settled).and_then(told);
        if let Some(known) = known.filter(|known| stamp.is_some() && known.stamp == stamp) {
            return Ok((known.clone(), false));
        }
        let text = read()?;
        let mark = hash_of(text.as_bytes());
        let file = known.filter(|known| known.mark == mark).map_or_else(|| parse(&text), |known| known.file.clone());
        Ok((Kept { file, mark, stamp }, true))
    }
}

/// The place where the files of one repo are kept.
pub struct Stored {
    head: Head,
    /// `None` for a repo nothing is kept of.
    place: Option<String>,
}

impl Stored {
    pub fn of(root: &str, env: &Env) -> Stored {
        let is_kept = has_own_cache_dir(env) || !is_temporary(root, env);
        let place = is_kept.then(|| join(Style::native(), &[&cache_dir(env), FOLDER, &(index_key(root) + ENDING)]));
        Stored { head: Head { read_by: READ_BY.clone(), root: root.to_string() }, place }
    }

    pub fn load(&self) -> Files {
        let text = self.place.as_ref().and_then(|place| local_files::read(place).ok()).unwrap_or_default();
        let mut lines = text.split(|byte| *byte == b'\n');
        let is_ours = lines.next().and_then(|head| serde_json::from_slice::<Head>(head).ok()).is_some_and(|head| head == self.head);
        let lines: Vec<&[u8]> = lines.filter(|_| is_ours).collect();
        let kept = parallel::map_behind(&lines, |line| serde_json::from_slice::<Kept>(line).ok());
        kept.into_iter().flatten().map(|kept| (kept.file.path.clone(), kept)).collect()
    }

    /// Writes all files of the repo when enough of them are `new`. A failure costs the next process its time, no more.
    pub fn save(&self, files: &Files, new: usize) {
        let Some(place) = self.place.as_ref().filter(|_| new >= LEAST_NEW) else { return };
        let head = serde_json::to_string(&self.head).ok();
        let files: Vec<&Kept> = files.values().collect();
        let lines = parallel::map_behind(&files, |kept| serde_json::to_string(kept).ok());
        let text: Vec<String> = head.into_iter().chain(lines.into_iter().flatten()).collect();
        let folder = dirname(Style::native(), place);
        let _ = fs::create_dir_all(&folder).and_then(|()| whole_write::write(place, text.join("\n")));
        drop_gone(&folder);
    }
}

/// Removes what was kept of a repo that is no longer there.
fn drop_gone(folder: &str) {
    use std::io::{BufRead, BufReader};
    let Ok(entries) = local_files::entries(folder) else { return };
    for path in entries.map(|entry| entry.path().to_string_lossy().into_owned()).filter(|path| path.ends_with(ENDING)) {
        let mut head = String::new();
        let is_read = local_files::open(&path).is_ok_and(|file| BufReader::new(file).read_line(&mut head).is_ok());
        let is_gone = serde_json::from_str::<Head>(&head).map_or(true, |head| !local_files::is_dir(&head.root));
        if is_read && is_gone {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract;
    use hook_core::testing::TempDir;
    use std::convert::Infallible;

    fn env(dir: &TempDir) -> Env {
        Env::from_pairs([("CLAUDE_KIT_CODE_INDEX_DIR", dir.path("index").as_str())])
    }

    fn long_ago(size: u64) -> Option<Stamp> {
        Some((SystemTime::now() - Duration::from_secs(90), size))
    }

    fn name(at: usize) -> String {
        format!("src/{at}.rs")
    }

    /// Takes one file; whether it was read, and parsed.
    fn taken(known: &Files, path: &str, stamp: Option<Stamp>, text: &str) -> (Kept, bool, bool) {
        let mut was_parsed = false;
        let read = || Ok::<_, Infallible>(text.to_string());
        let Ok((kept, was_read)) = Kept::now(known.get(path), stamp, read, |text| {
            was_parsed = true;
            extract::read(path, text)
        });
        (kept, was_read, was_parsed)
    }

    fn files(count: usize, stamp: Option<Stamp>, text: &str) -> Files {
        (0..count).map(|at| (name(at), taken(&Files::new(), &name(at), stamp, text).0)).collect()
    }

    #[test]
    fn a_new_process_reads_only_what_changed_and_parses_only_new_text() {
        let dir = TempDir::new("graph-stored");
        let (env, root, stamp) = (env(&dir), dir.path("."), long_ago(9));
        let text = "pub use a::b;\nfn one() { two(); }\n";
        let first = files(LEAST_NEW, stamp, text);
        Stored::of(&root, &env).save(&first, LEAST_NEW);
        let known = Stored::of(&root, &env).load();
        let (kept, was_read, _) = taken(&known, &name(0), stamp, "");
        assert!(!was_read && format!("{:?}", kept.file) == format!("{:?}", first[&name(0)].file));
        let (kept, was_read, was_parsed) = taken(&known, &name(1), long_ago(8), text);
        assert!(was_read && !was_parsed && kept.file.defines("one"));
        let (kept, _, was_parsed) = taken(&known, &name(2), long_ago(8), "fn three() {}\n");
        assert!(was_parsed && kept.file.defines("three") && !kept.file.defines("one"));
        assert!(Stored::of(&dir.path("other"), &env).load().is_empty(), "of another repo");
    }

    #[test]
    fn a_file_just_written_is_read_again_and_a_damaged_line_costs_only_its_file() {
        let dir = TempDir::new("graph-stored-damaged");
        let (env, root, stamp) = (env(&dir), dir.path("."), long_ago(9));
        let now = Some((SystemTime::now(), 9));
        let mut first = files(LEAST_NEW, stamp, "fn one() {}\n");
        first.insert(name(0), taken(&Files::new(), &name(0), now, "fn one() {}\n").0);
        let stored = Stored::of(&root, &env);
        stored.save(&first, LEAST_NEW);
        let place = stored.place.clone().expect("it is kept");
        let text = fs::read_to_string(&place).expect("written").replacen("src/1.rs", "\" src/1.rs", 1);
        whole_write::write(&place, text).expect("written");
        let known = stored.load();
        let read = |at: usize, stamp| taken(&known, &name(at), stamp, "fn one() {}\n").1;
        assert_eq!((read(0, now), read(1, stamp), read(2, stamp)), (true, true, false));
        whole_write::write(&place, "{\"read_by\":\"older code\",\"root\":\"\"}\n").expect("written");
        assert!(stored.load().is_empty());
    }

    #[test]
    fn little_is_not_written_and_a_repo_that_is_gone_is_dropped() {
        let dir = TempDir::new("graph-stored-gone");
        let env = env(&dir);
        dir.write("here/a", "");
        dir.write("gone/a", "");
        let kept = |folder: &str, count: usize| {
            let stored = Stored::of(&dir.path(folder), &env);
            stored.save(&files(count, long_ago(9), ""), count);
            stored.place.expect("it is kept")
        };
        assert!(!fs::exists(kept("here", LEAST_NEW - 1)).unwrap());
        let gone = kept("gone", LEAST_NEW);
        assert!(fs::exists(&gone).unwrap());
        fs::remove_dir_all(dir.path("gone")).unwrap();
        let here = kept("here", LEAST_NEW);
        assert!(fs::exists(here).unwrap() && !fs::exists(gone).unwrap());
    }
}
