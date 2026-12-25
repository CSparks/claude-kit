//! The cases that need real git repositories.

use std::fs;
use std::path::Path;

use kit_base::exec::git_try;
use kit_base::Env;

use super::check_roots::{check_trees, outermost_root};
use super::tests::scratch;
use super::turn_writes::{foreign_paths, record_session_path, record_turn_write, session_write_heads, session_writes, sessions_writing, turn_writes};
use crate::ignore_state::{capture_ignore, ignore_snapshot, new_ignored_sources, SourceTests};
use crate::turn_state::TurnStore;

fn git(env: &Env, cwd: &str, args: &[&str]) {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t", "-c", "protocol.file.allow=always"];
    all.extend_from_slice(args);
    let done = git_try(&all, cwd, env);
    assert!(done.ok, "git {args:?}: {}", done.out);
}

fn repo(env: &Env, name: &str) -> String {
    let dir = scratch(name);
    git(env, &dir, &["init", "-q"]);
    let top = git_try(&["rev-parse", "--show-toplevel"], &dir, env);
    top.out.trim().to_string()
}

fn put(root: &str, rel: &str, text: &str) {
    let path = Path::new(root).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn slashed(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

#[test]
fn hidden_rule_files_are_read_and_a_newly_hidden_source_is_found() {
    let env = Env::from_process();
    let d = repo(&env, "ignore");
    for (rel, text) in [(".gitignore", "build/\n"), ("tracked/.gitignore", "*.tmp\n"), ("src/a.mjs", "a\n")] {
        put(&d, rel, text);
    }
    git(&env, &d, &["add", "-A"]);
    git(&env, &d, &["commit", "-q", "-m", "seed"]);
    for (rel, text) in [("fresh/.gitignore", "*.log\n"), (".venv/.gitignore", "*\n"), (".venv/lib/x.py", "x\n"), ("build/out/deep/.gitignore", "*.o\n"), ("build/out/obj.o", "o\n")] {
        put(&d, rel, text);
    }
    let rules = capture_ignore(&d, &env).rules;
    let named = |rel: &str| rules.keys().any(|k| slashed(k).ends_with(&format!("/{rel}")));
    assert!(named("tracked/.gitignore") && named(".gitignore") && named("fresh/.gitignore") && named(".venv/.gitignore"));
    assert!(!named("build/out/deep/.gitignore"));

    let before = ignore_snapshot(&d, &env);
    put(&d, "src/hidden.mjs", "h\n");
    put(&d, "src/.gitignore", "hidden.mjs\n");
    let tests = SourceTests { is_source: &|p| p.ends_with(".mjs"), is_generated: &|_| false };
    assert!(new_ignored_sources(&d, &before, &capture_ignore(&d, &env), &tests, &env).contains(&"src/hidden.mjs".to_string()));
}

#[test]
fn concurrent_writers_keep_every_path_in_the_session_ledger() {
    let env = Env::from_process();
    let root = repo(&env, "swrites");
    put(&root, "seed.txt", "x\n");
    git(&env, &root, &["add", "seed.txt"]);
    git(&env, &root, &["commit", "-q", "-m", "seed"]);
    let turns = TurnStore { dir: scratch("swrites-state"), uid: None, dry_run: false };
    let wanted: Vec<String> = (0..12).flat_map(|who| (0..5).map(move |i| format!("crate/{who}-{i}.rs"))).collect();
    std::thread::scope(|scope| {
        for chunk in wanted.chunks(5) {
            let (turns, root, env) = (&turns, &root, &env);
            scope.spawn(move || chunk.iter().for_each(|p| record_session_path(turns, root, p, "S1", env)));
        }
    });
    let mine = session_writes(&turns, &root, "S1");
    assert!(wanted.iter().all(|p| mine.contains(p)));
    assert_eq!(session_write_heads(&turns, &root, "S1").len(), 60);
    assert!(foreign_paths(&turns, &root, &wanted, "S1", &env).is_empty());
    assert_eq!(sessions_writing(&turns, &root, &wanted)[0].count, 60);
    assert!(session_writes(&turns, &root, "S2").is_empty());

    let file = format!("{root}/new/deep/file.rs");
    assert_eq!(record_turn_write(&turns, &root, &file, "S3", 5, &env), "new/deep/file.rs");
    assert_eq!(turn_writes(&turns, &root, 5.0), ["new/deep/file.rs"]);
    assert!(turn_writes(&turns, &root, 6.0).is_empty());
}

#[test]
fn a_submodule_and_its_superproject_are_both_check_trees() {
    let env = Env::from_process();
    let parent = repo(&env, "roots-parent");
    let inner = format!("{parent}/rapid-game");
    fs::create_dir_all(&inner).unwrap();
    git(&env, &inner, &["init", "-q"]);
    git(&env, &inner, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let head = git_try(&["rev-parse", "HEAD"], &inner, &env).out;
    // What `git submodule add` leaves in the parent; that command alone can take half a minute.
    git(&env, &parent, &["update-index", "--add", "--cacheinfo", &format!("160000,{},rapid-game", head.trim())]);
    put(&parent, ".gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
    assert_eq!(slashed(&outermost_root(&inner, &env)), slashed(&parent));
    assert_eq!(slashed(&outermost_root(&parent, &env)), slashed(&parent));
    assert_eq!(check_trees(&inner, &env).len(), 2);
}
