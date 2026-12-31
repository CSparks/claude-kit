//! The agent transcripts of every session, found by file name. Each session's folder keeps its own index, made again only
//! when the names in that folder changed: a machine holds thousands of transcripts and every event asks for a few.

use std::collections::HashMap;
use std::panic::resume_unwind;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;

use kit_base::jspath::{self, Style};

use crate::folder_names::{names_in, Names};

/// A folder's files by [`file_key`].
type Files = HashMap<String, Vec<String>>;

struct Indexed {
    names: Arc<Names>,
    files: Arc<Files>,
}

static INDEXED: LazyLock<Mutex<HashMap<String, Indexed>>> = LazyLock::new(Mutex::default);

/// The transcripts under one Claude home, in the order of its folders.
#[derive(Debug, Default)]
pub struct AgentFiles(Vec<Arc<Files>>);

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub(crate) fn dirs_in(dir: &str) -> Vec<String> {
    names_in(dir).folders.iter().map(|name| join(&[dir, name])).collect()
}

/// Windows finds a file whatever the case of its name.
pub(crate) fn file_key(name: &str) -> String {
    if cfg!(windows) { name.to_lowercase() } else { name.to_string() }
}

/// Folders listed at once: a machine holds a hundred session folders, and each listing waits on the disk.
const LISTERS: usize = 8;

/// `each` of every item, in the items' order, on up to [`LISTERS`] threads.
pub(crate) fn spread<R: Send>(items: &[String], each: impl Fn(&str) -> R + Sync) -> Vec<R> {
    let share = items.len().div_ceil(LISTERS).max(1);
    thread::scope(|scope| {
        let parts: Vec<_> = items.chunks(share).map(|part| scope.spawn(|| part.iter().map(|item| each(item)).collect::<Vec<R>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// The files of `dir`, whose names are `names`.
fn index(dir: String, names: Arc<Names>) -> Arc<Files> {
    let mut held = INDEXED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(indexed) = held.get(&dir).filter(|indexed| Arc::ptr_eq(&indexed.names, &names)) {
        return indexed.files.clone();
    }
    let mut files = Files::new();
    for name in &names.others {
        files.entry(file_key(name)).or_default().push(join(&[&dir, name]));
    }
    let files = Arc::new(files);
    held.insert(dir, Indexed { names, files: files.clone() });
    files
}

impl AgentFiles {
    pub fn under(home: &str) -> AgentFiles {
        let sessions: Vec<String> = spread(&dirs_in(&join(&[home, "projects"])), dirs_in).into_iter().flatten().collect();
        let listed = spread(&sessions, |session| {
            let dir = join(&[session, "subagents"]);
            let names = names_in(&dir);
            (dir, names)
        });
        AgentFiles(listed.into_iter().filter(|(_, names)| !names.others.is_empty()).map(|(dir, names)| index(dir, names)).collect())
    }

    /// Every file of that name.
    pub fn named(&self, name: &str) -> Vec<String> {
        let key = file_key(name);
        self.0.iter().filter_map(|files| files.get(&key)).flatten().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn every_session_folder_is_listed_and_in_the_folders_order() {
        let home = std::env::temp_dir().join(format!("kit-agent-files-{}", std::process::id()));
        for project in 0..5 {
            for session in 0..7 {
                let dir = home.join(format!("projects/p{project}/s-{session}/subagents"));
                fs::create_dir_all(&dir).expect("made");
                fs::write(dir.join("agent-a1.jsonl"), "").expect("written");
            }
        }
        let found = |name: &str| -> Vec<String> { AgentFiles::under(&home.to_string_lossy()).named(name).iter().map(|path| jspath::slashed(path)).collect() };
        let paths = found("agent-a1.jsonl");
        let mut ordered = paths.clone();
        ordered.sort();
        assert_eq!((paths.len(), &paths), (35, &ordered));

        let changed = home.join("projects/p2/s-3/subagents");
        fs::write(changed.join("agent-b2.jsonl"), "").expect("written");
        assert_eq!(found("agent-b2.jsonl").len(), 1, "a transcript added since is found");
        fs::remove_file(changed.join("agent-a1.jsonl")).expect("removed");
        assert_eq!(found("agent-a1.jsonl").len(), 34, "a removed one is not");
        fs::remove_dir_all(&home).expect("removed");
        assert_eq!(found("agent-a1.jsonl").len(), 0);
    }

    #[test]
    fn a_folder_is_indexed_again_only_when_its_names_were_listed_again() {
        let dir = join(&[&std::env::temp_dir().to_string_lossy(), "kit-agent-index"]);
        let names = Arc::new(Names { folders: Vec::new(), others: vec!["agent-a1.jsonl".into()] });
        let first = index(dir.clone(), names.clone());
        assert!(Arc::ptr_eq(&first, &index(dir.clone(), names)));
        let more = Arc::new(Names { folders: Vec::new(), others: vec!["agent-a1.jsonl".into(), "agent-b2.jsonl".into()] });
        assert_eq!(index(dir, more).len(), 2);
    }
}
