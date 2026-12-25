//! The cases of hooks/framework-pin.test.mjs and framework-pin-hooks.test.mjs on throwaway repos: an upstream, and
//! consumers that carry it as the submodule `rapid-game`. The registry is a fixture; no real framework checkout is
//! read or written.

use std::cell::Cell;
use std::process::Command;

use hook_core::testing::{TempDir, TestCall, TEST_NOW_MS};
use hook_core::{Check, Verdict};
use hook_framework_pin::{FrameworkPin, CHECK};
use hook_parity::kit_root;
use kit_background_facts::{Facts, Job};
use kit_base::Env;
use serde_json::json;

const SUB: &str = "rapid-game";
const TRUSTED: &str = "https://example.test/owner/framework.git";
const HOOK_FILE: &str = ".githooks/pre-push";
const HOOK_TEXT: &str = "#!/bin/sh\nexit 0\n";
const LOCK: &str = "version = 3\n\n[[package]]\nname = \"game\"\nversion = \"0.1.0\"\ndependencies = [\n \"rg-core\",\n]\n\n[[package]]\nname = \"rg-core\"\nversion = \"0.1.0\"\n";

static INLINE: Facts = Facts::starting_with(Job::run);
static PIN: FrameworkPin = FrameworkPin::with(&INLINE);

const MINUTE_MS: i64 = 60_000;

struct World {
    dir: TempDir,
    now_ms: Cell<i64>,
}

impl World {
    fn new(label: &str) -> World {
        let world = World { dir: TempDir::new(label), now_ms: Cell::new(TEST_NOW_MS) };
        world.dir.write("projects.json", "{\"projects\":{}}");
        world.dir.write("home/.gitconfig", "[user]\n\tname = t\n\temail = t@t\n[protocol \"file\"]\n\tallow = always\n[core]\n\tautocrlf = false\n");
        world
    }

    fn env(&self) -> Vec<(String, String)> {
        let machine = Env::from_process();
        let mut env: Vec<(String, String)> = ["PATH", "PATHEXT", "SystemRoot", "SystemDrive", "windir", "ComSpec", "TEMP", "TMP"]
            .iter()
            .filter_map(|name| machine.get(name).map(|value| (name.to_string(), value.to_string())))
            .collect();
        for (name, below) in [
            ("HOME", "home"),
            ("USERPROFILE", "home"),
            ("CLAUDE_KIT_REGISTRY", "projects.json"),
            ("CLAUDE_KIT_CACHE_DIR", "cache"),
            ("CLAUDE_KIT_TURN_STATE", "state"),
        ] {
            env.push((name.to_string(), self.dir.path(below)));
        }
        for name in ["GIT_AUTHOR_DATE", "GIT_COMMITTER_DATE"] {
            env.push((name.to_string(), "2026-06-15T12:00:00Z".to_string()));
        }
        env
    }

    fn git(&self, cwd: &str, args: &[&str]) -> String {
        let done = Command::new("git").args(args).current_dir(cwd).env_clear().envs(self.env()).output().expect("git");
        assert!(done.status.success(), "git {args:?} in {cwd}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8_lossy(&done.stdout).trim().to_string()
    }

    fn write(&self, dir: &str, file: &str, text: &str) {
        let path = std::path::Path::new(dir).join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, text).expect("write");
    }

    fn commit(&self, dir: &str, message: &str, files: &[(&str, &str)]) -> String {
        for (file, text) in files {
            self.write(dir, file, text);
        }
        self.git(dir, &["add", "-A"]);
        self.git(dir, &["commit", "-q", "-m", message]);
        self.git(dir, &["rev-parse", "HEAD"])
    }

    fn init(&self, name: &str) -> String {
        let dir = self.dir.path(name);
        std::fs::create_dir_all(&dir).expect("folder");
        self.git(&dir, &["init", "-q", "-b", "main"]);
        dir
    }

    fn upstream(&self, name: &str) -> String {
        let dir = self.init(name);
        let core = "[package]\nname = \"rg-core\"\nversion = \"0.1.0\"\n";
        self.commit(&dir, "init", &[("a.txt", "a\n"), ("crates/core/Cargo.toml", core), ("crates/core/src/lib.rs", "// core\n")]);
        dir
    }

    /// `(root, submodule)` of a superproject pinned at `up`'s main.
    fn consumer(&self, name: &str, up: &str) -> (String, String) {
        let root = self.init(name);
        self.write(&root, "Cargo.lock", LOCK);
        self.git(&root, &["submodule", "add", "-q", up, SUB]);
        self.commit(&root, "base", &[]);
        let sub = self.dir.path(&format!("{name}/{SUB}"));
        (root, sub)
    }

    fn call(&self, root: &str, fetch: bool) -> TestCall {
        let start = json!({ "hook_event_name": "SessionStart", "cwd": root, "session_id": self.dir.path("") });
        let mut call = TestCall::new(start).cwd(root).kit_root(&kit_root()).now_ms(self.now_ms.get());
        for (name, value) in self.env() {
            call = call.env(&name, &value);
        }
        if !fetch {
            call = call.env("CLAUDE_KIT_PIN_FETCH", "0");
        }
        call
    }

    fn start(&self, root: &str, fetch: bool) -> String {
        let verdict: Verdict = self.call(root, fetch).run(&PIN);
        verdict.expect("the check ran").printed.trim_end().to_string()
    }

    /// What a start prints once a run has looked at the repo as it is now.
    fn report(&self, root: &str, fetch: bool) -> String {
        self.now_ms.set(self.now_ms.get() + 2 * MINUTE_MS);
        self.start(root, fetch);
        self.start(root, fetch)
    }

    fn news(&self) -> Vec<String> {
        INLINE.news(&self.dir.path(""), self.now_ms.get())
    }

    /// The JavaScript's report of the same repo, with no fetch.
    fn javascript(&self, root: &str) -> String {
        let hook = format!("{}/hooks/legacy/framework-pin.mjs", kit_root().replace('\\', "/"));
        let done = Command::new("node")
            .arg(hook)
            .current_dir(root)
            .env_clear()
            .envs(self.env())
            .env("CLAUDE_KIT_PIN_FETCH", "0")
            .stdin(std::process::Stdio::null())
            .output()
            .expect("node");
        String::from_utf8_lossy(&done.stdout).trim_end().to_string()
    }

    /// Both say the same, the port's answer's age and its line on the age of the last fetch aside.
    fn agree(&self, root: &str) -> String {
        let javascript = self.javascript(root);
        let text = self.report(root, false).replace(", checked under a minute ago ---", " ---");
        let rust: Vec<&str> = text.lines().filter(|l| !l.starts_with("!! origin/main of ")).collect();
        assert_eq!(rust.join("\n"), javascript);
        javascript
    }
}

#[test]
fn a_repo_that_consumes_nothing_starts_no_program_and_says_nothing() {
    let world = World::new("pin-plain");
    let plain = world.init("plain");
    let verdict = world.call(&plain, true).assert_within(CHECK, hook_core::Budget::ORDINARY);
    assert_eq!(verdict.unwrap().printed, "");
}

#[test]
fn the_pin_and_its_delta_read_as_the_hook_reads_them() {
    let world = World::new("pin-delta");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    assert!(world.agree(&root).contains("behind 0 / ahead 0"));

    for (message, file) in [("core: one", "a.txt"), ("core: two", "crates/core/src/lib.rs"), ("core: three", "b.txt")] {
        world.commit(&up, message, &[(file, message)]);
    }
    for i in 0..9 {
        world.commit(&up, &format!("bulk {i}"), &[(&format!("bulk/{i}.txt"), "x")]);
    }
    world.git(&sub, &["fetch", "-q", "origin", "main"]);
    let text = world.agree(&root);
    assert!(text.contains("behind 12 / ahead 0") && text.contains("+4 more") && text.contains("may break: game"), "{text}");
}

#[test]
fn local_work_and_its_forecast_read_as_the_hook_reads_them() {
    let world = World::new("pin-work");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    world.commit(&sub, "mine a", &[("a.txt", "mine\n")]);
    world.commit(&up, "upstream a", &[("a.txt", "theirs\n"), ("new.txt", "theirs\n")]);
    world.git(&sub, &["fetch", "-q", "origin", "main"]);
    world.write(&sub, "a.txt", "edited again\n");
    world.write(&sub, "new.txt", "mine\n");
    let head = world.git(&sub, &["rev-parse", "HEAD"]);

    let first = world.report(&root, false);
    assert!(first.contains("fetch skipped") && first.contains("LOCAL RAPID-GAME WORK"), "{first}");
    let text = world.agree(&root);
    assert!(text.contains("your edits overlap upstream in a.txt"), "{text}");
    assert!(text.contains("untracked new.txt would collide"), "{text}");
    assert!(text.contains("your local commits conflict with origin/main in a.txt"), "{text}");
    assert_eq!(world.git(&sub, &["rev-parse", "HEAD"]), head, "the report moves nothing");
}

#[test]
fn an_unpushed_pin_a_held_tree_and_the_other_consumers_read_as_the_hook_reads_them() {
    let world = World::new("pin-held");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    let (other, _) = world.consumer("other", &up);
    // As git names them: a temp folder's short Windows name would not match the root the check is given.
    let named = |p: &str| world.git(p, &["rev-parse", "--show-toplevel"]);
    world.dir.write("projects.json", &json!({ "projects": { "game": named(&root), "other-game": named(&other) } }).to_string());
    world.commit(&sub, "unpushed pin target", &[("mine.txt", "mine\n")]);
    world.commit(&root, "pin to an unpushed commit", &[]);
    let text = world.agree(&root);
    assert!(text.contains("is not on origin/main") && text.contains("other consumers' pins: other-game "), "{text}");
    assert!(!text.contains("pins: game "), "the project lists itself: {text}");

    let lock = json!({ "lane": "root", "id": "j1", "pid": std::process::id(), "host": host() }).to_string();
    world.write(&root, "target/broker/subtree/rapid-game.lock", &lock);
    let held = world.agree(&root);
    assert!(held.contains("broker holds the tree") && !held.contains("LOCAL RAPID-GAME WORK"), "{held}");
}

fn host() -> String {
    String::from_utf8_lossy(&Command::new("hostname").output().expect("hostname").stdout).trim().to_string()
}

#[test]
fn a_fetch_that_failed_is_told() {
    let world = World::new("pin-fetch");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    world.git(&sub, &["remote", "set-url", "origin", &world.dir.path("missing")]);
    let text = world.report(&root, true);
    assert!(text.contains("!! FETCH FAILED (") && !text.contains("fetch skipped"), "{text}");
}

#[test]
fn a_config_that_names_a_program_gets_no_fetch_and_the_program_never_runs() {
    let world = World::new("pin-config");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    let marker = world.dir.path("ran").replace('\\', "/");
    let program = format!("sh -c 'echo ran > {marker}'");
    let ran = || std::path::Path::new(&marker).exists();
    let start = || world.report(&root, true);
    let unjudged = |key: &str| {
        world.git(&sub, &["config", key, &program]);
        let text = start();
        assert!(text.contains("git was not run in rapid-game") && !text.contains("pre-push gate"), "{key}: {text}");
        assert!(!ran(), "{key}: {text}");
        world.git(&sub, &["config", "--unset", key]);
    };

    // A fetch from a local path runs the upload-pack program the repository names.
    unjudged("remote.origin.uploadpack");
    unjudged("core.sshCommand");

    world.git(&sub, &["config", "protocol.ext.allow", "always"]);
    world.git(&sub, &["remote", "set-url", "origin", &format!("ext::{program}")]);
    let text = start();
    assert!(!ran(), "{text}");

    // An address on an allowed key alone: the checkout passes and the fetch is still not started.
    world.git(&sub, &["config", "--unset", "protocol.ext.allow"]);
    let text = start();
    assert!(text.contains("!! FETCH FAILED (not fetched: a remote address names a helper program)"), "{text}");
    assert!(!ran(), "{text}");
}

#[test]
fn a_start_says_what_it_does_not_know_and_the_next_event_tells_it() {
    let world = World::new("pin-fetched");
    let up = world.upstream("up");
    let (root, _) = world.consumer("game", &up);
    let first = world.start(&root, true);
    assert!(first.starts_with("--- FRAMEWORK PIN (KIT-D141): not checked ") && first.lines().count() == 1, "{first}");
    let told = world.news().join("\n");
    assert!(told.starts_with("FRAMEWORK PIN (KIT-D141): rapid-game: pin ") && told.contains("behind 0"), "{told}");
    assert_eq!(world.news(), [""; 0], "it is told once");

    world.commit(&up, "core: more", &[("a.txt", "more\n")]);
    world.now_ms.set(world.now_ms.get() + 5 * MINUTE_MS);
    let old = world.start(&root, true);
    assert!(old.starts_with("--- FRAMEWORK PIN (KIT-D141), checked 5 minutes ago ---") && old.contains("behind 0"), "{old}");
    let told = world.news().join("\n");
    assert!(told.contains("behind 1") && !told.contains("FETCH FAILED") && !told.contains("pre-push gate"), "only what is new: {told}");
}

#[test]
fn refs_that_were_never_fetched_or_are_old_are_said_so_at_the_start() {
    let world = World::new("pin-stale");
    let up = world.upstream("up");
    let (root, sub) = world.consumer("game", &up);
    let warned = |text: &str| text.lines().find(|l| l.starts_with("!! origin/main of rapid-game ")).map(str::to_string);
    let never = warned(&world.report(&root, false)).expect("a line");
    assert!(never.contains("no successful fetch on record") && never.contains("git -C rapid-game fetch origin main"), "{never}");

    world.git(&sub, &["fetch", "-q", "origin", "main"]);
    assert_eq!(warned(&world.report(&root, false)), None);

    let fetch_head = std::path::Path::new(&sub).join(world.git(&sub, &["rev-parse", "--git-path", "FETCH_HEAD"]));
    // Counted from the test call's clock, which stands a few minutes past its start.
    let two_days_ago = std::time::UNIX_EPOCH + std::time::Duration::from_millis(TEST_NOW_MS.unsigned_abs() - 2 * 24 * 60 * 60 * 1000);
    std::fs::File::options().write(true).open(&fetch_head).and_then(|f| f.set_modified(two_days_ago)).expect("FETCH_HEAD");
    let old = warned(&world.report(&root, false)).expect("a line");
    assert!(old.contains("was last fetched 2 days ago"), "{old}");

    // A fetch that fails empties FETCH_HEAD and sets its time to now.
    let failed = Command::new("git").args(["fetch", "-q", "origin", "no-such-branch"]).current_dir(&sub).output().expect("git");
    assert!(!failed.status.success() && std::fs::read(&fetch_head).expect("FETCH_HEAD").is_empty(), "{failed:?}");
    let after = warned(&world.report(&root, false)).expect("a line");
    assert!(after.contains("no successful fetch on record"), "{after}");
}

#[test]
fn a_consumer_start_waits_for_no_program() {
    static UNSTARTED: Facts = Facts::starting_with(|_| {});
    static FOREGROUND: FrameworkPin = FrameworkPin::with(&UNSTARTED);
    let world = World::new("pin-cost");
    let up = world.upstream("up");
    let (root, _) = world.consumer("game", &up);
    world.call(&root, true).assert_within(&FOREGROUND, FOREGROUND.budget()).expect("the check ran");
}

fn hook_line(text: &str) -> String {
    text.lines().find(|l| l.contains("pre-push gate")).unwrap_or("").to_string()
}

#[test]
fn only_a_verified_submodule_is_wired_and_a_set_hooks_path_is_kept() {
    let world = World::new("pin-wire");
    let up = world.upstream("up");
    world.commit(&up, "gate", &[(HOOK_FILE, HOOK_TEXT)]);
    world.commit(&up, "gate", &[(".gitattributes", "* -text\n")]);
    let framework = world.init("framework");
    world.git(&framework, &["pull", "-q", &up, "main"]);
    world.git(&framework, &["remote", "add", "origin", TRUSTED]);
    world.git(&framework, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let register = |listed: bool| {
        let trusted = if listed { vec![framework.clone()] } else { Vec::new() };
        world.dir.write("projects.json", &json!({ "projects": { SUB: framework }, "trustedScripts": trusted }).to_string());
    };
    let (root, sub) = world.consumer("game", &up);
    let set_origin = |url: &str| world.git(&sub, &["config", "remote.origin.url", url]);
    let hooks_path = || {
        let done = Command::new("git").args(["config", "--local", "--get", "core.hooksPath"]).current_dir(&sub).output().expect("git");
        String::from_utf8_lossy(&done.stdout).trim().to_string()
    };
    let refused = |what: &str, wanted: &str| {
        let line = hook_line(&world.report(&root, false));
        assert!(line.starts_with("!! pre-push gate NOT wired:") && line.contains(wanted) && !line.contains("core.hooksPath"), "{what}: {line}");
        assert_eq!(hooks_path(), "", "{what}");
    };

    set_origin("https://example.test/other/framework.git");
    register(true);
    refused("another origin", "not the registered framework's");
    for url in ["https://example.test/owner/framework/extra", "https://example.test@evil.test/owner/framework.git", "git@example.test:owner/framework.git"] {
        set_origin(url);
        refused(url, "not verified as the framework's");
    }
    set_origin(TRUSTED);
    register(false);
    refused("an unlisted framework", "trust-scripts");
    register(true);
    world.write(&sub, HOOK_FILE, "#!/bin/sh\nexit 3\n");
    refused("a modified hook file", "hooks folder differs");
    world.git(&sub, &["checkout", "-q", "--", HOOK_FILE]);
    world.write(&sub, ".githooks/post-checkout", HOOK_TEXT);
    refused("an untracked file among the hooks", "hooks folder differs");
    std::fs::remove_file(std::path::Path::new(&sub).join(".githooks/post-checkout")).expect("written above");

    set_origin("https://EXAMPLE.test/owner/framework/");
    let wired = hook_line(&world.report(&root, false));
    assert_eq!(wired, "pre-push gate: wired (core.hooksPath set by this check)");
    assert_eq!(hooks_path(), ".githooks");
    assert_eq!(hook_line(&world.report(&root, false)), "pre-push gate: wired");

    world.git(&sub, &["config", "core.hooksPath", "mine"]);
    let kept = hook_line(&world.report(&root, false));
    assert!(kept.contains("Wire it: git -C '") && kept.ends_with("config core.hooksPath '.githooks'"), "{kept}");
    assert_eq!(hooks_path(), "mine");
}

#[test]
fn a_check_states_its_name() {
    assert_eq!((CHECK.name(), CHECK.check_id()), ("framework-pin", "pin-report"));
}
