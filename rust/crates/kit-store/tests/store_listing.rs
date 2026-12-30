//! The time and size a folder's listing gives are the ones each file gives when it is asked itself.

use std::fs;
use std::io::Write;
use std::path::Path;

use kit_base::stat_cache::mtime_ms;
use kit_store::tickets::id_utils::stat_store_files;

/// How many files there are, and those whose listed time or size is not the file's own.
fn told_apart(ai_dir: &Path) -> (usize, Vec<String>) {
    let files = stat_store_files(ai_dir);
    let differs = |rel_path: &str, listed: (f64, u64)| fs::metadata(ai_dir.join(rel_path)).map_or(true, |own| (mtime_ms(&own), own.len()) != listed);
    let apart = files.iter().filter(|file| differs(&file.rel_path, (file.mtime_ms, file.size))).map(|file| file.rel_path.clone()).collect();
    (files.len(), apart)
}

#[test]
fn a_listed_file_has_the_time_and_size_of_the_file() {
    let ai = std::env::temp_dir().join(format!("kit-listing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&ai);
    let archive = ai.join("tickets/archive");
    fs::create_dir_all(&archive).expect("folders");
    fs::write(ai.join("tickets/A-T1-a.md"), "one\n").expect("written");
    fs::write(archive.join("A-T2-b.md"), "two\n").expect("written");
    assert_eq!(told_apart(&ai), (2, vec![]));
    for round in 0..20 {
        fs::OpenOptions::new().append(true).open(ai.join("tickets/A-T1-a.md")).and_then(|mut file| writeln!(file, "{round}")).expect("appended");
        fs::write(ai.join("new"), format!("{round}\n")).and_then(|()| fs::rename(ai.join("new"), archive.join("A-T2-b.md"))).expect("replaced");
        assert_eq!(told_apart(&ai), (2, vec![]), "round {round}");
    }
    fs::remove_dir_all(&ai).expect("removed");
}

/// `KIT_PARITY_CWD=<project> cargo test -p kit-store --test store_listing -- --ignored --nocapture`
#[test]
#[ignore = "reads the store of the project KIT_PARITY_CWD names"]
fn a_real_store_is_listed_as_its_files_are() {
    let project = std::env::var("KIT_PARITY_CWD").expect("KIT_PARITY_CWD names a project");
    let (count, apart) = told_apart(&Path::new(&project).join(".ai"));
    println!("{count} files, {} apart: {apart:?}", apart.len());
    assert!(count > 0 && apart.is_empty());
}
