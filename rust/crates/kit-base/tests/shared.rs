//! What several crates share: the git time limit, the JavaScript space class and `path.relative`.

mod common;

use std::time::{Duration, Instant};

use common::{init_repo, Scratch};
use kit_base::exec::{git, git_try, git_try_within, run_status_within};
use kit_base::jspath::{relative, Style};
use kit_base::jstext::{is_space, SPACE_CLASS};
use kit_base::Env;
use serde_json::json;

#[test]
fn a_git_past_its_limit_is_ended_and_told_as_a_failure() {
    let scratch = Scratch::new();
    let repo = scratch.folder("repo");
    init_repo(&repo);
    let env = Env::from_process();
    let hangs = ["-c", "alias.hang=!node -e \"console.log('partial'); setTimeout(() => {}, 20000)\"", "hang"];
    let started = Instant::now();
    let done = git_try_within(&hangs, &repo, &env, 3_000);
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
    assert!(!done.ok && done.out.ends_with("was ended: it ran past 3000 ms"), "{done:?}");
    assert!(git_try(&["rev-parse", "--is-inside-work-tree"], &repo, &env).ok);
    assert_eq!(git(&["rev-parse", "--verify", "-q", "nothing"], &repo, &env), "");
}

#[test]
fn a_tool_past_its_limit_is_a_failure_with_no_output() {
    let env = Env::from_process();
    let hangs = ["-e", "console.log('partial'); setTimeout(() => {}, 20000)"];
    let started = Instant::now();
    let done = run_status_within("node", &hangs, ".", &env, 3_000);
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
    assert_eq!((done.code, done.out.as_str()), (1, ""));
}

#[test]
fn the_space_class_is_the_javascripts_own() {
    let script = r"console.log(JSON.stringify([...Array(0x110000).keys()].filter((n) => /\s/u.test(String.fromCodePoint(n)))));";
    let theirs = common::node(script, &json!(null));
    let pattern = regex::Regex::new(&format!("[{SPACE_CLASS}]")).expect("regex");
    let fancy = fancy_regex::Regex::new(&format!("[{SPACE_CLASS}]")).expect("fancy-regex");
    let all = || (0..0x11_0000).filter_map(char::from_u32);
    let ours: Vec<u32> = all().filter(|c| pattern.is_match(&c.to_string())).map(u32::from).collect();
    assert_eq!(json!(ours), theirs);
    assert_eq!(json!(all().filter(|c| is_space(*c)).map(u32::from).collect::<Vec<_>>()), theirs);
    assert!(ours.iter().filter_map(|n| char::from_u32(*n)).all(|c| fancy.is_match(&c.to_string()).unwrap_or(false)));
}

#[test]
fn relative_paths_are_nodes_own() {
    let win = [
        (r"C:\a\b", r"C:\a\b"), (r"C:\a\b", r"c:\A\b\c\d"), (r"C:\a\b", r"C:\a\x"), (r"C:\a", r"D:\b"),
        (r"C:\", r"C:\a"), (r"C:\a\b\c", r"C:\"),
    ];
    let posix = [("/a/b", "/c"), ("/", "/c/d"), ("/a/B", "/a/b"), ("/a/b", "/a/b")];
    let script = "const path = await import('node:path'); console.log(JSON.stringify([input.win.map(([a, b]) => \
        path.default.win32.relative(a, b)), input.posix.map(([a, b]) => path.default.posix.relative(a, b))]));";
    let theirs = common::node(script, &json!({ "win": win, "posix": posix }));
    let of = |style, pairs: &[(&str, &str)]| pairs.iter().map(|(a, b)| relative(style, a, b)).collect::<Vec<_>>();
    assert_eq!(json!([of(Style::Win32, &win), of(Style::Posix, &posix)]), theirs);
}
