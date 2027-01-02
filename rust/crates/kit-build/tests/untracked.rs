//! A tree with many untracked files: build output is left out of the comparison, the rest is recorded and followed.

use std::path::Path;

use kit_base::exec::git;
use kit_base::Env;
use kit_build::align::{align_sources, content_dir, read_json};

const MANY: usize = 1_500;

fn write(root: &Path, relative: &str, text: &str) {
    let file = root.join(relative);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("a fixture folder");
    std::fs::write(file, text).expect("a fixture file");
}

fn recorded(target: &str) -> Vec<String> {
    let ledgers = std::fs::read_dir(content_dir(target)).expect("a ledger folder").flatten();
    let ledger = ledgers.map(|entry| entry.path()).find(|path| !path.ends_with("last-build.json")).expect("a ledger");
    read_json(&ledger).expect("a ledger")[""]["overlay"].as_object().expect("the files").keys().cloned().collect()
}

#[test]
fn many_untracked_files_are_compared_without_the_build_output() {
    let dir = std::env::temp_dir().join(format!("kit-untracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write(&dir, "src/lib.rs", "one\n");
    let (root, env) = (dir.to_string_lossy().replace('\\', "/"), Env::from_process());
    let run = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
        all.extend_from_slice(args);
        git(&all, &root, &env)
    };
    run(&["init", "-q"]);
    run(&["add", "-A"]);
    run(&["commit", "-qm", "one"]);
    (0..MANY).for_each(|i| write(&dir, &format!("target/logs/{i}.txt"), "x\n"));
    (0..MANY).for_each(|i| write(&dir, &format!("captures/{i}.txt"), "x\n"));
    write(&dir, "src/new.rs", "one\n");
    // Git names the folder as it resolves it, which the build's folder is spelled from.
    let top = run(&["rev-parse", "--show-toplevel"]).trim().to_string();
    let target = format!("{top}/out");

    align_sources(&root, &target, &env).expect("a first record");
    let listed = recorded(&target);
    assert_eq!(listed.len(), MANY + 1, "the captures and the new source");
    assert!(listed.iter().all(|path| !path.starts_with("target/")) && listed.contains(&"src/new.rs".to_string()));

    write(&dir, "src/new.rs", "two\n");
    assert_eq!(align_sources(&root, &target, &env).expect("a second record"), 1);
    let _ = std::fs::remove_dir_all(dir);
}
