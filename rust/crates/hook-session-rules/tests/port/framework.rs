use hook_session_rules::framework_drift::discover::{framework_checkouts, is_submodule_of};
use hook_session_rules::framework_drift::git_dir_check::read_git_pointer;
use hook_session_rules::framework_drift::repo_config_check::inert_config;
use hook_session_rules::framework_drift::safe_git::verified_git_dir;
use hook_session_rules::framework_drift::state::read_drift;
use hook_session_rules::framework_pin::state::read_pin_state;
use hook_session_rules::framework_pin::submodule::{broker_holds, submodule_path};
use hook_session_rules::Host;
use kit_store::frameworks::frameworks::Framework;
use kit_store::registry::Registry;
use serde_json::{json, Map, Value};

use crate::support::{env_in, git, kit_root, node, repo, TempDir};

fn framework() -> Framework {
    Framework { name: Some("rapid-game".to_string()), submodule: Some("rapid-game".to_string()), ..Framework::default() }
}

const CONFIGS: [&str; 24] = [
    "[core]\n\tbare = false\r",
    "[core]\n# c\r",
    "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = x\n",
    "[core]\r\n\tbare = false\r\n",
    "[CORE] bare = true ; trailing\n",
    "[core]\n\tfsmonitor = evil\n",
    "[filter \"trap\"]\n\tclean = evil\n",
    "[include]\n\tpath = x\n",
    "[core]\n\tpager = evil\n",
    "[alias]\n\tst = !evil\n",
    "[core] fsmonitor = evil\n",
    "[core]\n\tbare = false\rfsmonitor = evil\n",
    "[core]\n\tbare = false\u{2028}fsmonitor = evil\n",
    "[core]\n\tbare = a \\\n",
    "[core]\n\tbare = a \\\u{a0}\n",
    "\u{feff}[core]\n\tbare = false\n",
    "[core]\n\u{85}\n",
    "[core]\n\u{a0}bare\u{a0}=\u{a0}1\n",
    "bare = 1\n",
    "[core]\n\tbar\u{e9} = 1\n",
    "[submodule \"a\\\"b\"]\n\tupdate = !evil\n",
    "[branch \"x\"]\n\tvscode-merge-base = origin/main\n# c\n",
    "[core \"x]\n",
    "",
];

const POINTERS: [&str; 10] =
    ["gitdir: ../x\n", "gitdir: x\r\n\r\n", "gitdir:  x\n", "gitdir: x \n", "gitdir: x\ny\n", " gitdir: x\n", "gitdir: \n", "gitdir: x\u{a0}\n", "gitdir: \u{feff}x", "gitdir: a b"];

#[test]
fn the_config_and_pointer_readers_answer_as_the_javascript_does() {
    let dir = TempDir::new("configs");
    let body = "const c = await lib('hooks/legacy/lib/framework-drift/repo-config-check.mjs'); const g = await lib('hooks/legacy/lib/framework-drift/git-dir-check.mjs'); \
                return [input.configs.map(c.inertConfig), input.pointers.map((p) => g.readGitPointer(p, 'gitdir: '))];";
    let theirs = node(&dir, &env_in(&dir), body, &json!({ "configs": CONFIGS, "pointers": POINTERS }));
    let ours = json!([CONFIGS.map(inert_config), POINTERS.map(|p| read_git_pointer(p, "gitdir: "))]);
    for (i, config) in CONFIGS.iter().enumerate() {
        assert_eq!(ours[0][i], theirs[0][i], "{config:?}");
    }
    assert_eq!(ours[1], theirs[1]);
    assert_eq!(CONFIGS.map(inert_config)[..6], [false, false, true, true, true, false]);
}

#[test]
fn a_checkout_is_read_only_when_its_git_paths_and_config_pass() {
    let dir = TempDir::new("drift");
    let env = env_in(&dir);
    let kit = kit_root();
    let host = Host { env: &env, kit_root: &kit };
    let checkout = repo(&dir.path("dev/proj-a/rapid-game"));
    dir.write("dev/proj-a/rapid-game/f.rs", "fn f() { 2 }\n");
    dir.write("dev/proj-a/rapid-game/new.rs", "n");
    let drift = read_drift(&checkout, host);
    assert_eq!((drift.tracked_edits, drift.untracked, drift.drifted, drift.unverified), (vec!["f.rs".to_string()], vec!["new.rs".to_string()], true, false));
    assert!(drift.since_ms.is_some() && drift.local_commits.is_empty(), "with no origin/main the log fails and lists none");

    let mut redirected = env.clone();
    redirected.set("GIT_DIR", &dir.path("not-a-repo"));
    redirected.set("GIT_WORK_TREE", &dir.path("not-a-tree"));
    assert_eq!(read_drift(&checkout, Host { env: &redirected, kit_root: &kit }).tracked_edits, ["f.rs"], "inherited GIT_* never redirect");

    git(&checkout, &["config", "core.fsmonitor", "evil"]);
    let refused = read_drift(&checkout, host);
    assert!(refused.unverified && !refused.drifted && !verified_git_dir(&checkout));

    let outer = repo(&dir.path("dev/proj-c"));
    std::fs::create_dir_all(dir.path("dev/proj-c/rapid-game/.git")).expect("fixture");
    assert!(read_drift(&format!("{outer}/rapid-game"), host).unverified, "an empty .git never falls back to the repository above");

    std::fs::create_dir_all(dir.path("outside")).expect("fixture");
    std::fs::create_dir_all(dir.path("dev/proj-d/rapid-game")).expect("fixture");
    git(&dir.path("dev/proj-d/rapid-game"), &["init", "-q", "--separate-git-dir", &dir.path("outside/g")]);
    assert!(!verified_git_dir(&dir.path("dev/proj-d/rapid-game")), "a pointer out of the parent folder");
    assert!(!verified_git_dir(&dir.path("dev/absent")));
}

#[test]
fn only_a_project_and_its_real_submodules_are_registered_and_the_pin_reads_alike() {
    let dir = TempDir::new("census");
    let env = env_in(&dir);
    let source = repo(&dir.path("elsewhere/source"));
    let consumer = dir.path("dev/consumer");
    std::fs::create_dir_all(&consumer).expect("fixture");
    git(&consumer, &["init", "-q"]);
    git(&consumer, &["submodule", "add", "-q", &source.replace('\\', "/"), "rapid-game"]);
    git(&consumer, &["commit", "-q", "-m", "pin"]);
    let sub = dir.path("dev/consumer/rapid-game");
    git(&sub, &["config", "core.autocrlf", "false"]);
    dir.write("dev/consumer/rapid-game/new.rs", "n");
    repo(&dir.path("dev/stray/rapid-game"));
    std::fs::create_dir_all(dir.path("dev/unlisted")).expect("fixture");
    repo(&dir.path("dev/rapid-game-refactor"));

    let mut projects = Map::new();
    projects.insert("consumer".to_string(), Value::String(consumer.clone()));
    projects.insert("unlisted".to_string(), Value::String(dir.path("dev/unlisted")));
    let registry = Registry { projects, ..Registry::default() };
    let found = framework_checkouts(&[framework()], &registry, &env);
    let flags: Vec<(bool, bool)> = found.iter().map(|c| (c.path.replace('\\', "/").ends_with("consumer/rapid-game"), c.registered)).collect();
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(flags.iter().filter(|(_, registered)| *registered).count(), 1, "{found:?}");
    assert!(flags.contains(&(true, true)));
    // The system temp folder is never scanned as a folder of projects.
    let mut in_temp = env.clone();
    in_temp.set("TEMP", &dir.path("dev"));
    in_temp.set("TMPDIR", &dir.path("dev"));
    assert!(framework_checkouts(&[framework()], &registry, &in_temp).iter().all(|c| c.path.replace('\\', "/").ends_with("consumer/rapid-game")));
    assert!(is_submodule_of(&consumer, "rapid-game") && !is_submodule_of(&dir.path("dev/stray"), "rapid-game"));

    assert_eq!(submodule_path(&consumer, &framework()).as_deref(), Some("rapid-game"));
    assert_eq!(submodule_path(&dir.path("dev/unlisted"), &framework()), None);
    assert_eq!(broker_holds(&consumer, "rapid-game"), None);

    let pin = read_pin_state(&consumer, "rapid-game", false, &env);
    let body = "const s = await lib('hooks/legacy/lib/framework-pin/state.mjs'); const d = await lib('hooks/legacy/lib/framework-drift/discover.mjs'); \
                return [s.readPinState(input.root, 'rapid-game', {}), s.readPinState(input.root, 'rapid-game', { held: true }), d.isSubmoduleOf(input.root, 'rapid-game')];";
    let theirs = node(&dir, &env, body, &json!({ "root": consumer }));
    let held = read_pin_state(&consumer, "rapid-game", true, &env);
    let as_json = |p: &hook_session_rules::framework_pin::state::PinState| {
        json!({
            "gitlink": p.gitlink, "origin": p.origin, "gitlinkKnown": p.gitlink_known, "gitlinkOnOrigin": p.gitlink_on_origin, "behind": p.behind, "ahead": p.ahead,
            "head": p.tree.head, "branch": p.tree.branch, "trackedEdits": p.tree.tracked_edits, "untracked": p.tree.untracked, "localCommits": p.tree.local_commits,
        })
    };
    assert_eq!(json!([as_json(&pin), as_json(&held), true]), theirs);
    assert_eq!((pin.tree.untracked.as_slice(), pin.gitlink_on_origin), (&["new.rs".to_string()][..], true));
}
