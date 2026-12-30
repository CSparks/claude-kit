//! What a file says is kept from one question to the next and read again once the file changed.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use hook_core::testing::TempDir;
use kit_base::Env;
use kit_store::command::Call;

/// Its registry of frameworks says which submodules are read too.
const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

fn asked(line: &[&str], cwd: &str) -> String {
    let words = line.iter().map(|word| (*word).to_string()).collect();
    kit_graph::run(&Call::new(words, cwd.to_string(), Env::from_process(), KIT.to_string(), 0)).expect("an answer").stdout
}

fn write_long_ago(dir: &TempDir, path: &str, text: &str, ago: u64) {
    dir.write(path, text);
    let file = std::fs::File::options().write(true).open(dir.path(path)).expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(ago)).expect("a time");
}

#[test]
fn a_changed_file_is_read_again_and_a_kept_one_has_the_path_of_the_root_asked_about() {
    let dir = TempDir::new("kept");
    write_long_ago(&dir, "app/a.rs", "fn one() {}\n", 90);
    let surface = |cwd: &str, path: &str| asked(&["--query", "surface", path], &dir.path(cwd));
    assert!(surface(".", "app/a.rs").contains("\"one\""));
    assert!(surface("app", "a.rs").contains("\"one\""));
    assert!(asked(&["--query", "defines", "one"], &dir.path("app")).contains("\"a.rs\""));
    write_long_ago(&dir, "app/a.rs", "fn two() {}\n", 60);
    assert!(surface(".", "app/a.rs").contains("\"two\""));
    std::fs::remove_file(dir.path("app/a.rs")).expect("removed");
    assert_eq!(surface(".", "app/a.rs").trim(), "[]");
}

#[test]
fn a_reader_of_a_written_graph_finds_it_whole_while_others_write_it() {
    let dir = TempDir::new("kept-out");
    write_long_ago(&dir, "repo/a.rs", "fn one() {}\n", 90);
    let (repo, file, done) = (dir.path("repo"), dir.path("out/graph.json"), AtomicBool::new(false));
    let write = || (0..20).for_each(|_| assert!(asked(&["--out", "../out/graph.json"], &repo).contains("1 files")));
    write();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                // Windows may refuse the open while the name changes hands.
                if let Ok(text) = std::fs::read_to_string(&file) {
                    assert!(text.starts_with('{') && text.ends_with('}'), "{} letters", text.len());
                }
            }
        });
        let writers = [scope.spawn(write), scope.spawn(write)].map(std::thread::ScopedJoinHandle::join);
        done.store(true, Ordering::Relaxed);
        assert!(writers.iter().all(Result::is_ok));
    });
    assert_eq!(std::fs::read_dir(dir.path("out")).expect("written").count(), 1);
}

/// A repo of this many files uses the search index and is kept on disk.
const MANY: usize = 60;

#[test]
fn a_new_process_reads_the_texts_of_the_search_index_and_keeps_what_it_read() {
    let dir = TempDir::new("kept-index");
    let index = dir.path("index");
    for at in 0..MANY {
        write_long_ago(&dir, &format!("repo/{at}.rs"), "fn one() {}\n", 90);
    }
    assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path("repo")).status().expect("git starts").success());
    let call = |words: &[&str]| {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_CODE_INDEX_DIR", &index);
        Call::new(words.iter().map(|word| (*word).to_string()).collect(), dir.path("repo"), env, KIT.to_string(), 0)
    };
    kit_q::entry::run(&call(&["code", "one"])).expect("the index is made");
    // Another text of the same time and size tells where the text was taken from.
    write_long_ago(&dir, "repo/0.rs", "fn two() {}\n", 90);
    let time = std::fs::metadata(dir.path("repo/1.rs")).expect("there").modified().expect("a time");
    std::fs::write(dir.path("repo/1.rs"), "fn six() {}\n").expect("written");
    std::fs::File::options().write(true).open(dir.path("repo/1.rs")).expect("open").set_modified(time).expect("a time");
    let defines = |name: &str| kit_graph::run(&call(&["--query", "defines", name])).expect("an answer").stdout;
    assert!(defines("two").contains("\"0.rs\""), "its time is another");
    assert!(defines("one").contains("\"1.rs\"") && !defines("six").contains("1.rs"));
    let kept = std::fs::read_dir(dir.path("index/graph")).expect("kept").flatten().next().expect("one repo").path();
    assert_eq!(std::fs::read_to_string(kept).expect("text").lines().count(), MANY + 1);
}

/// `KIT_PARITY_CWD=<checkout> cargo test -p kit-graph --test kept -- --ignored --nocapture`
#[test]
#[ignore = "reads the checkout KIT_PARITY_CWD names"]
fn the_time_of_a_question_about_a_real_project() {
    let cwd = std::env::var("KIT_PARITY_CWD").expect("KIT_PARITY_CWD names a checkout");
    let done = AtomicBool::new(false);
    let work = || (0..200_000u64).fold(0u64, |sum, n| std::hint::black_box(sum.wrapping_mul(31) ^ n));
    let timed = || {
        let start = Instant::now();
        std::hint::black_box(work());
        start.elapsed()
    };
    let alone = (0..200).map(|_| timed()).max();
    std::thread::scope(|scope| {
        // Stands for a check the service answers meanwhile.
        let beside = scope.spawn(|| {
            let mut all = Vec::new();
            while !done.load(Ordering::Relaxed) {
                all.push(timed());
                std::thread::sleep(Duration::from_millis(5));
            }
            all.sort();
            all
        });
        ask_all(&cwd);
        done.store(true, Ordering::Relaxed);
        let all = beside.join().expect("no panic");
        println!("a short piece of work: at most {alone:?} alone; beside the questions, half within {:?}, at most {:?}", all[all.len() / 2], all.last());
    });
}

fn ask_all(cwd: &str) {
    for line in [&["--query", "defines", "main"], &["--query", "defines", "main"], &["--query", "defines", "new"], &["--query", "importers-of", "Cargo.toml"]] {
        let start = Instant::now();
        let told = asked(line, cwd);
        println!("{line:?}: {} ms, {} letters", start.elapsed().as_millis(), told.len());
    }
}
