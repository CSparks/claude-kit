//! What a publish and a step back leave in the runtime folder, and what refuses them.

mod place;

use std::fs;

use kit_base::published_link::make;
use place::{names, Place, BACK, PUBLISH};
use serde_json::{json, Value};

const EXE: &str = std::env::consts::EXE_SUFFIX;

fn has_no_rest(place: &Place) -> bool {
    !names(&place.runtime()).iter().any(|name| name.starts_with(".staging-") || name == "publish.lock")
}

#[test]
fn a_copy_is_the_committed_tree_and_not_what_is_being_written() {
    let place = Place::new("publish-tree");
    place.write("agents/worker.md", "text\n");
    place.write("server/package.json", "{}\n");
    let sha = place.commit();
    place.write("scripts/lib.txt", "half an edit");
    place.write("scripts/new.txt", "not committed");
    place.dir.write("kit/node_modules/dep/file", "own");
    place.dir.write("kit/server/node_modules/dep/file", "server's");
    let answer = place.publish(&[]);
    assert_eq!((answer.code, answer.stderr.as_str()), (0, ""));
    let current = kit_base::jspath::join(kit_base::jspath::Style::native(), &[&place.runtime(), "current"]);
    assert_eq!(answer.stdout, format!("runtime: {sha} -> {current}\nrun kit scripts from {current}/scripts/ (q.mjs, t.mjs, cap.mjs)\nLIVE: `current` leads to {sha}\n"));
    let held = |file: &str| fs::read_to_string(place.dir.path(&format!("runtime/current/{file}"))).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!((held("scripts/lib.txt"), held("scripts/new.txt")), ("one\n".to_string(), String::new()));
    assert_eq!((held("node_modules/dep/file"), held("server/node_modules/dep/file")), ("own".to_string(), "server's".to_string()));
    let dates: Value = serde_json::from_str(&held("agents-added.json")).unwrap();
    assert!(dates["worker"].as_u64().is_some_and(|at| at > 0), "{dates}");
    place.dir.write("runtime/current/.cache/shared", "one cache");
    assert_eq!(fs::read_to_string(place.dir.path("runtime/cache/shared")).unwrap(), "one cache");
    assert_eq!((place.current(), place.previous()), (sha, String::new()));
    assert!(has_no_rest(&place));
}

#[test]
fn nothing_runs_outside_its_npm_script() {
    let place = Place::new("publish-script");
    place.commit();
    let said = |script: Option<&str>, args: &[&str]| {
        let answer = place.call_as(script, args);
        assert_eq!((answer.code, answer.stdout.as_str()), (1, ""));
        answer.stderr
    };
    let publish = "runtime-publish: refusing - run `npm run publish:runtime`, which exports the committed HEAD and moves `current`.\n";
    let back = "runtime-publish: refusing - run `npm run publish:back`, which returns `current` to the copy it left.\n";
    assert_eq!((said(None, &[]).as_str(), said(Some(BACK), &[]).as_str()), (publish, publish));
    assert_eq!((said(None, &["--back"]).as_str(), said(Some(PUBLISH), &["--back"]).as_str()), (back, back));
    assert!(!fs::exists(place.runtime()).unwrap());
}

#[test]
fn a_step_back_returns_to_the_copy_that_was_left_and_the_next_comes_forward() {
    let place = Place::new("publish-back");
    let none = "no earlier published copy to go back to (none recorded); `current` is unchanged\nNOT LIVE: `current` leads to no copy\n";
    assert_eq!(place.back().stderr, format!("runtime-publish: {none}"));
    let first = place.published();
    assert_eq!((place.back().code, place.current()), (1, first.clone()));
    let second = place.published();
    assert_eq!(place.previous(), format!("{first}\n"));
    for (to, left) in [(&first, &second), (&second, &first)] {
        let answer = place.back();
        assert!(answer.code == 0 && answer.stdout.starts_with(&format!("runtime: back to {to} -> ")), "{answer:?}");
        assert!(answer.stdout.ends_with(&format!("\nLIVE: `current` leads to {to}\n")), "{answer:?}");
        assert_eq!((&place.current(), place.previous()), (to, format!("{left}\n")));
    }
    assert_eq!(place.publish(&[]).code, 0);
    assert_eq!(place.previous(), format!("{first}\n"), "a publish of what `current` leads to leaves the way back");
    fs::remove_dir_all(place.copy(&first)).unwrap();
    assert!(place.back().stderr.contains(&format!("no earlier published copy to go back to ({first})")));
    assert_eq!(place.current(), second);
    assert!(has_no_rest(&place));
}

/// The record is written before `current` moves; a machine that dies between the two leaves these.
#[test]
fn a_move_that_was_recorded_and_never_happened_loses_no_way_back() {
    let place = Place::new("publish-cut-off");
    let (first, second) = (place.published(), place.published());
    place.dir.write("runtime/previous", &format!("{second}\n"));
    let answer = place.back();
    assert_eq!(answer.stderr, format!("runtime-publish: no earlier published copy to go back to (none recorded); `current` is unchanged\nNOT LIVE: `current` leads to {second}\n"));

    place.dir.write("runtime/previous", &format!("{second}\n{first}\n"));
    let answer = place.back();
    assert_eq!((answer.code, place.current(), place.previous()), (0, first.clone(), format!("{second}\n")), "{answer:?}");

    place.dir.write("runtime/previous", &format!("{first}\n{second}\n"));
    let third = place.published();
    assert_eq!((place.current(), place.previous()), (third, format!("{first}\n")));
}

/// A Rust workspace of one small program, and the list of the programs a copy has to hold.
fn with_program(place: &Place, list: &Value) {
    place.write("rust/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"tiny\"]\n");
    place.write("rust/tiny/Cargo.toml", "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    place.write("rust/tiny/src/main.rs", "fn main() {}\n");
    place.write("rust/Cargo.lock", "version = 4\n\n[[package]]\nname = \"tiny\"\nversion = \"0.1.0\"\n");
    place.write("rust/published-programs.json", &list.to_string());
}

#[test]
fn a_copy_holds_the_programs_its_own_commit_names_or_is_not_published() {
    let place = Place::new("publish-programs");
    let plain = place.published();
    let program = format!("bin/tiny{EXE}");
    with_program(&place, &json!({ "tiny": ["tiny"] }));
    let whole = place.commit();
    place.write("rust/published-programs.json", &json!({ "tiny": ["tiny", "uncommitted"] }).to_string());
    let answer = place.publish(&[]);
    assert_eq!((answer.code, place.current()), (0, whole.clone()), "{}", answer.stderr);
    assert_eq!(names(&place.dir.path("runtime/current/bin")), [format!("tiny{EXE}")]);

    let held = place.dir.path(&format!("runtime/{whole}/{program}"));
    let built = fs::read(&held).unwrap();
    // What a scanner, a power cut and a copy that was cut off leave.
    let harms: [&dyn Fn() -> std::io::Result<()>; 3] = [&|| fs::remove_file(&held), &|| fs::write(&held, ""), &|| fs::write(&held, &built[..built.len() / 2])];
    for (at, harm) in harms.iter().enumerate() {
        harm().unwrap();
        assert_eq!(place.publish(&[]).code, 0);
        let ran = std::process::Command::new(&held).status();
        assert!(ran.is_ok_and(|ran| ran.success()), "a copy that lost a program gets it back: {at}");
    }
    assert_eq!(names(&place.dir.path("runtime/current/bin")), [format!("tiny{EXE}")]);

    with_program(&place, &json!({ "tiny": ["tiny", "beta"] }));
    let short = place.commit();
    let answer = place.publish(&[]);
    assert_eq!(answer.stderr, format!("runtime-publish: not published, `current` is unchanged: the build left out beta{EXE}\nNOT LIVE: `current` leads to {whole}\n"));
    place.write("rust/tiny/src/main.rs", "fn main() { no such thing }\n");
    let broken = place.commit();
    let answer = place.publish(&[]);
    assert!(answer.code == 1 && answer.stderr.contains("the release build of tiny failed (cargo build --locked ended with 101."), "{}", answer.stderr);
    assert!([short, broken].iter().all(|sha| !fs::exists(place.copy(sha)).unwrap()));
    assert_eq!((place.current(), place.previous()), (whole, format!("{plain}\n")));
    assert!(has_no_rest(&place));
}

/// A page whose builder writes the files a page has, its title from `ui/src`.
fn with_page(place: &Place, title: &str) {
    place.write("rust/web-page/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"build\"]\n");
    place.write("rust/web-page/Cargo.lock", "version = 3\n\n[[package]]\nname = \"build-page\"\nversion = \"0.1.0\"\n");
    place.write("rust/web-page/build/Cargo.toml", "[package]\nname = \"build-page\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    place.write(
        "rust/web-page/build/src/main.rs",
        "fn main() {\n    let out = std::env::args().nth(1).unwrap();\n    std::fs::create_dir_all(format!(\"{out}/fonts\")).unwrap();\n    for name in [\"page.js\", \"page_bg.wasm\", \"page.css\", \"fonts/a.woff2\"] {\n        std::fs::write(format!(\"{out}/{name}\"), name).unwrap();\n    }\n    std::fs::write(format!(\"{out}/index.html\"), include_str!(\"../../../../ui/src/title.txt\")).unwrap();\n}\n",
    );
    place.write("ui/src/title.txt", title);
}

#[test]
fn a_copy_brings_the_page_of_its_own_commit_and_one_that_does_not_build_is_not_published() {
    let place = Place::new("publish-page");
    place.published();
    assert!(!fs::exists(place.dir.path("runtime/current/web-page")).unwrap(), "a commit without a page");
    with_page(&place, "one");
    let first = place.commit();
    place.write("ui/src/title.txt", "not committed");
    assert_eq!(place.publish(&[]).code, 0);
    let page = |sha: &str, file: &str| fs::read_to_string(format!("{}/web-page/{file}", place.copy(sha))).unwrap_or_default();
    assert_eq!((place.current(), page(&first, "index.html"), page(&first, "fonts/a.woff2")), (first.clone(), "one".into(), "fonts/a.woff2".into()));
    place.write("ui/src/title.txt", "one");

    // The same sources need no build: the folder the page is built in stays gone.
    let built = place.dir.path("runtime/cargo-target");
    fs::remove_dir_all(&built).unwrap();
    let second = place.published();
    assert_eq!((page(&second, "index.html"), page(&second, "fonts/a.woff2"), fs::exists(&built).unwrap()), ("one".into(), "fonts/a.woff2".into(), false));

    // A copy that lost a file of its page, or was made by a publisher that knew of none, gets it.
    fs::write(format!("{}/web-page/page.js", place.copy(&second)), "").unwrap();
    assert_eq!((place.publish(&[]).code, page(&second, "page.js")), (0, "page.js".to_string()));
    fs::remove_dir_all(format!("{}/web-page", place.copy(&second))).unwrap();
    assert_eq!((place.publish(&[]).code, page(&second, "index.html")), (0, "one".to_string()));

    place.write("ui/src/title.txt", "");
    let empty = place.commit();
    let answer = place.publish(&[]);
    assert_eq!(answer.stderr, format!("runtime-publish: not published, `current` is unchanged: the web page was built without index.html\nNOT LIVE: `current` leads to {second}\n"));
    place.write("rust/web-page/build/src/main.rs", "fn main() { no such thing }\n");
    let broken = place.commit();
    let answer = place.publish(&[]);
    assert!(answer.code == 1 && answer.stderr.contains("`current` is unchanged: the build of the web page failed (cargo ended with 101)"), "{}", answer.stderr);
    assert!([empty, broken].iter().all(|sha| !fs::exists(place.copy(sha)).unwrap()));
    assert_eq!(place.current(), second);
    assert!(has_no_rest(&place));
}

#[test]
fn a_copy_in_which_no_check_would_run_is_not_published() {
    let place = Place::new("publish-wiring");
    let first = place.published();
    with_program(&place, &json!({}));
    place.write("hooks/hooks.json", "{}\n");
    let sha = place.commit();
    let answer = place.publish(&[]);
    assert!(answer.stderr.starts_with("runtime-publish: not published, `current` is unchanged.\n  - hooks/hooks.json does not load "), "{}", answer.stderr);
    assert_eq!((answer.code, place.current(), fs::exists(place.copy(&sha)).unwrap()), (1, first.clone(), false));
    fs::create_dir_all(place.copy(&sha)).unwrap();
    for (file, text) in [("rust/Cargo.toml", "\n"), ("rust/published-programs.json", "{}"), ("hooks/hooks.json", "{}")] {
        place.dir.write(&format!("runtime/{sha}/{file}"), text);
    }
    assert_eq!((place.publish(&[]).code, place.current()), (1, first), "a copy that is there is judged anew");
}

#[test]
fn text_that_sessions_would_not_get_refuses_a_publish_until_the_version_moves() {
    let place = Place::new("publish-drift");
    let manifests = |claude: &str, codex: &str| {
        place.write(".claude-plugin/plugin.json", &json!({ "version": claude }).to_string());
        place.write(".codex-plugin/plugin.json", &json!({ "version": codex }).to_string());
    };
    let install = |commit: &str| {
        let record = json!({ "plugins": { "claude-kit@claude-kit": [{ "version": "1.0.0", "gitCommitSha": commit }] } });
        place.dir.write("home/.claude/plugins/installed_plugins.json", &record.to_string());
    };
    manifests("1.0.0", "1.0.0");
    place.write("agents/worker.md", "tools: Read\n");
    place.commit();
    install(&place.git(&["rev-parse", "HEAD"]));
    let published = place.published();

    place.write("agents/worker.md", "tools: Read, Bash\n");
    place.commit();
    place.write(".claude-plugin/plugin.json", "{\"version\":\"9.9.9\"}");
    let drift = "refusing to publish; `current` is unchanged.\n  - 1 agent/skill/command/hook file(s) changed since the plugin cache was copied, under plugin version 1.0.0, so sessions would keep the old text: agents/worker.md. Bump the version in both .claude-plugin/plugin.json and .codex-plugin/plugin.json, commit, then publish.\n";
    assert_eq!(place.publish(&[]).stderr, format!("runtime-publish: {drift}NOT LIVE: `current` leads to {published}\n"), "an uncommitted version counts for nothing");

    manifests("1.0.1", "1.0.0");
    place.commit();
    assert!(place.publish(&[]).stderr.contains("  - .claude-plugin/plugin.json is 1.0.1 and .codex-plugin/plugin.json is 1.0.0: bump both to the same version.\n"));
    assert_eq!(place.current(), published);

    manifests("1.0.0", "1.0.0");
    install("deadbeefdeadbeefdeadbeefdeadbeefdeadbeef");
    place.commit();
    let answer = place.publish(&[]);
    assert!(answer.code == 0 && answer.stderr.contains("a commit this repo does not hold"), "{answer:?}");
}

/// A program that fails and says why, in the place of the hook service.
fn failing_service() -> Vec<u8> {
    if cfg!(windows) { fs::read(format!(r"{}\System32\where.exe", std::env::var("SystemRoot").unwrap())).unwrap() } else { b"#!/bin/sh\necho no; exit 1\n".to_vec() }
}

#[test]
fn the_machines_service_is_told_of_its_own_runtime_folder_and_of_no_other() {
    let mut place = Place::new("publish-service");
    let program = place.dir.path(&format!("kit/bin/hook-service{EXE}"));
    place.write("bin/x", "");
    fs::write(&program, failing_service()).unwrap();
    #[cfg(unix)]
    fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    place.dir.write("service/service.json", "{}");
    place.published();
    make(&place.dir.path("same"), &place.runtime()).unwrap();
    for own in ["same", "runtime"] {
        place.env.set("CLAUDE_KIT_RUNTIME", &place.dir.path(own));
        let answer = place.publish(&[]);
        assert!(answer.code == 1 && !answer.stderr.is_empty() && answer.stdout.starts_with("runtime: "), "{own}: {answer:?}");
    }
    fs::remove_file(place.dir.path("service/service.json")).unwrap();
    assert_eq!(place.publish(&[]).code, 0, "no service runs, so none is started");
}
