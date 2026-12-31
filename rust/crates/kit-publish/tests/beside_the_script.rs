//! The same steps by this publisher and by scripts/runtime-publish.mjs, each on a runtime folder of its own: what is printed,
//! the exit code and everything the folder then holds are the same. This program is also the `cargo` both of them start.
//!
//! With `KIT_PUBLISH_COPY_OF=<runtime folder>` a second round starts from two copies of that folder's `current`, `previous` and
//! two oldest copies, and publishes HEAD of this checkout into each. The folder itself is only read.

mod place;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use kit_base::iso_time::iso_string;
use kit_base::published_link::make;
use kit_base::runtime_path::is_sealed_copy_name;
use kit_base::{jspath, Clock, Env};
use kit_broker::lock::hostname;
use kit_store::command::{Answer, Call};
use place::{age, names, waiting_program, Place, Running, BACK, PUBLISH};
use serde_json::{json, Value};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const COPY_OF: &str = "KIT_PUBLISH_COPY_OF";
/// The program the stand-in for cargo does not make.
const LEFT_OUT: &str = "STAND_IN_LEFT_OUT";
const DEAD_PID: u32 = 2_147_483_646;
const EXE: &str = std::env::consts::EXE_SUFFIX;

/// `cargo build --release --manifest-path <tree>/rust/Cargo.toml -p …`: puts a file in the place of each program.
fn stand_in(args: &[String]) {
    let manifest = args.iter().position(|arg| arg == "--manifest-path").map(|at| &args[at + 1]).unwrap();
    let list = fs::read_to_string(Path::new(manifest).with_file_name("published-programs.json")).unwrap();
    let list: Value = serde_json::from_str(&list).unwrap();
    let out = Path::new(&std::env::var("CARGO_TARGET_DIR").unwrap()).join("release");
    fs::create_dir_all(&out).unwrap();
    // Compared with the rest of the folder: both have to ask the real cargo for the same, from the same place.
    let asked = args.iter().filter(|arg| *arg != manifest).cloned().collect::<Vec<_>>().join(" ");
    fs::write(out.join("asked.txt"), format!("{asked}\n{}\n", std::env::current_dir().unwrap().display())).unwrap();
    for package in args.iter().enumerate().filter(|(at, _)| *at > 0 && args[at - 1] == "-p").map(|(_, package)| package) {
        for name in list[package].as_array().unwrap().iter().filter_map(Value::as_str).filter(|name| std::env::var(LEFT_OUT).as_deref() != Ok(name)) {
            fs::write(out.join(format!("{name}{EXE}")), format!("the program {name}")).unwrap();
        }
    }
}

/// `cargo run … -p build-page -- <folder>`: puts a file in the place of each the web page needs.
fn stand_in_for_page(args: &[String]) {
    let out = args.last().unwrap();
    fs::create_dir_all(out).unwrap();
    for name in ["index.html", "page.js", "page_bg.wasm", "page.css"] {
        fs::write(format!("{out}/{name}"), name).unwrap();
    }
}

const FILE: &str = "file";

/// What a folder holds, and where each link leads. Paths in the runtime folder are written alike for all.
fn held(runtime: &str) -> BTreeMap<String, String> {
    fn walk(runtime: &str, below: &str, found: &mut BTreeMap<String, String>) {
        for name in names(&format!("{runtime}/{below}")) {
            let path = format!("{below}/{name}");
            let full = format!("{runtime}{path}");
            let meta = fs::symlink_metadata(&full).unwrap();
            if fs::read_link(&full).is_ok() {
                found.insert(path, format!("-> {}", alike(&jspath::realpath(&full).unwrap_or_default(), &jspath::realpath(runtime).unwrap())));
            } else if meta.is_dir() {
                found.insert(path.clone(), "folder".to_string());
                walk(runtime, &path, found);
            } else {
                found.insert(path, FILE.to_string());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(runtime, "", &mut found);
    found
}

fn alike(text: &str, runtime: &str) -> String {
    let native = runtime.replace('/', std::path::MAIN_SEPARATOR_STR);
    [runtime, &native, &native.replace('\\', "\\\\")].iter().fold(text.to_string(), |text, spelled| text.replace(spelled, "<runtime>"))
}

/// Both publishers of the checkout `repo`, each with a runtime folder.
struct Pair {
    repo: String,
    env: Env,
    ours: String,
    theirs: String,
}

impl Pair {
    fn of_ours(&self, env: &Env, args: &[&str]) -> Answer {
        let words = ["--repo", &self.repo, "--runtime", &self.ours].iter().chain(args).map(|word| word.to_string()).collect();
        kit_publish::run(&Call::new(words, self.repo.clone(), env.clone(), String::new(), Clock::system().now_ms)).unwrap()
    }

    fn of_theirs(&self, env: &Env, args: &[&str]) -> Answer {
        let script = format!("{}/scripts/runtime-publish.mjs", self.repo);
        let ran = Command::new("node").args([script.as_str(), "--runtime", &self.theirs]).args(args).current_dir(&self.repo).env_clear().envs(env.iter()).output().unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Answer { stdout: text(&ran.stdout), stderr: text(&ran.stderr), code: ran.status.code().unwrap() }
    }

    /// One step by both, on what both folders are given alike before it.
    fn step(&self, name: &str, script: Option<&str>, args: &[&str]) -> Answer {
        let mut env = self.env.clone();
        if let Some(script) = script {
            env.set("npm_lifecycle_event", script);
        }
        // Only this publisher ends by saying where `current` leads.
        let rest = |text: &str| text.split_inclusive('\n').filter(|line| !line.starts_with("LIVE: ") && !line.starts_with("NOT LIVE: ")).collect::<String>();
        let told = |answer: Answer, runtime: &str| Answer { stdout: rest(&alike(&answer.stdout, runtime)), stderr: rest(&alike(&answer.stderr, runtime)), code: answer.code };
        let ours = told(self.of_ours(&env, args), &self.ours);
        let theirs = told(self.of_theirs(&env, args), &self.theirs);
        assert_eq!(ours, theirs, "{name}: what is printed, ours first");
        let (mut left, right) = (held(&self.ours), held(&self.theirs));
        // Only this publisher records program sizes and hashes and brings the web page.
        let is_ours = |path: &str| {
            let below = path.trim_start_matches('/').split_once('/').map_or("", |(_, below)| below);
            ["program-sizes.json", "program-sha256.json", "page-files.json", "web-page", "page-out"].iter().any(|own| below == *own || below.starts_with(&format!("{own}/")))
        };
        left.retain(|path, _| !is_ours(path));
        let differs: Vec<_> = left.iter().filter(|(path, what)| right.get(*path) != Some(what)).chain(right.iter().filter(|(path, _)| !left.contains_key(*path))).collect();
        assert!(differs.is_empty(), "{name}: {differs:?}");
        for path in left.iter().filter(|(_, what)| *what == FILE).map(|(path, _)| path) {
            let ours = fs::read(format!("{}{path}", self.ours)).unwrap();
            let theirs = fs::read(format!("{}{path}", self.theirs)).unwrap();
            if path == "/cargo-target/release/asked.txt" {
                let asked = std::str::from_utf8(&ours).unwrap();
                let rest = asked.strip_prefix("build --locked ").expect("native Cargo build must use --locked");
                assert_eq!(format!("build {rest}").as_bytes(), theirs, "{name}: other arguments or cwd differ");
            } else {
                assert!(ours == theirs, "{name}: {path} has other bytes");
            }
        }
        println!("ok    {name}: exit code {}, {} entries alike", ours.code, left.len());
        ours
    }

    fn in_both(&self, act: impl Fn(&str)) {
        act(&self.ours);
        act(&self.theirs);
    }
}

/// A runtime of 64 bytes or 8.3 spelling would not be found again in the output, so both are spelled as the system does.
fn folder(place: &Place, name: &str) -> String {
    fs::create_dir_all(place.dir.path(name)).unwrap();
    jspath::realpath(&place.dir.path(name)).unwrap()
}

/// Puts this program as `cargo` before every other in the PATH of `env`.
fn stand_in_for_cargo(place: &Place, env: &mut Env) {
    let path = folder(place, "path");
    fs::copy(std::env::current_exe().unwrap(), format!("{path}/cargo{EXE}")).unwrap();
    let separator = if cfg!(windows) { ';' } else { ':' };
    env.set("PATH", &format!("{path}{separator}{}", env.get("PATH").unwrap_or("")));
}

fn copy_scripts(place: &Place, below: &str) {
    for name in names(&format!("{KIT}/{below}")) {
        let from = format!("{KIT}/{below}/{name}");
        if Path::new(&from).is_dir() {
            copy_scripts(place, &format!("{below}/{name}"));
        } else if name.ends_with(".mjs") && !name.ends_with(".test.mjs") {
            place.write(&format!("{below}/{name}"), &fs::read_to_string(&from).unwrap());
        }
    }
}

fn whole_life(place: &mut Place) {
    copy_scripts(place, "scripts");
    copy_scripts(place, "hooks/lib");
    place.write(".gitignore", "node_modules/\n");
    place.write("agents/worker.md", "tools: Read\n");
    place.write("package.json", r#"{ "scripts": { "test": "git --version" } }"#);
    // The script reads its own list when it loads, with a workspace or without.
    place.write("rust/published-programs.json", "{}");
    place.dir.write("kit/node_modules/dep/file", "x");
    let mut env = place.env.clone();
    stand_in_for_cargo(place, &mut env);
    let mut pair = Pair { repo: jspath::realpath(&place.repo()).unwrap(), env, ours: folder(place, "ours"), theirs: folder(place, "theirs") };

    let mut shas = vec![place.commit()];
    pair.step("a publish outside its script", None, &[]);
    pair.step("a step back outside its script", Some(PUBLISH), &["--back"]);
    pair.step("a step back with nothing published", Some(BACK), &["--back"]);
    assert_eq!(pair.step("the first publish", Some(PUBLISH), &[]).code, 0);

    place.write("rust/Cargo.toml", "[workspace]\n");
    place.write("rust/published-programs.json", r#"{ "one": ["alpha", "beta"], "two": ["gamma"] }"#);
    place.write("hooks/hooks.json", "{}\n");
    place.commit();
    assert_eq!(pair.step("a copy no check would run in", Some(PUBLISH), &[]).code, 1);
    place.write("hooks/hooks.json", r#"{ "modules": ["./service-module/module.js"] }"#);
    place.write("hooks/service-module/module.js", "x");
    shas.push(place.commit());
    pair.in_both(|runtime| fs::remove_dir_all(format!("{runtime}/cargo-target")).unwrap());
    pair.env.set(LEFT_OUT, "beta");
    assert_eq!(pair.step("a build that leaves a program out", Some(PUBLISH), &[]).code, 1);
    pair.env.remove(LEFT_OUT);
    assert_eq!(pair.step("a publish with programs", Some(PUBLISH), &[]).code, 0);
    pair.in_both(|runtime| fs::remove_file(format!("{runtime}/{}/bin/gamma{EXE}", shas[1])).unwrap());
    assert_eq!(pair.step("a copy that lost a program", Some(PUBLISH), &[]).code, 0);
    for name in ["a step back", "a step forward"] {
        assert_eq!(pair.step(name, Some(BACK), &["--back"]).code, 0);
    }

    locks(&pair);
    prunes(place, &pair, &mut shas);
    drift(place, &pair);

    let owed = json!({ "sha": "abc1234", "files": ["a", "b"], "state": "pending", "failed": [], "pid": 1, "startedAt": "then", "finishedAt": null });
    let told = |answer: Answer| (answer.code, answer.stdout.lines().last().unwrap_or_default().to_string());
    pair.in_both(|runtime| fs::write(format!("{runtime}/publish-followup.json"), owed.to_string()).unwrap());
    assert_eq!(told(pair.of_ours(&pair.env, &["--followup"])), told(pair.of_theirs(&pair.env, &["--followup"])));
    let records = [&pair.ours, &pair.theirs].map(|runtime| {
        let mut record: Value = serde_json::from_str(&fs::read_to_string(format!("{runtime}/publish-followup.json")).unwrap()).unwrap();
        assert!(record["pid"].take().is_u64() && record["finishedAt"].take().is_string());
        serde_json::to_string_pretty(&record).unwrap()
    });
    assert!(records[0] == records[1] && records[0].contains("\"passed\""), "{records:?}");
    println!("ok    owed tests: one record");
}

fn locks(pair: &Pair) {
    let since = iso_string(Clock::system().now_ms - 7 * 60_000 - 1000);
    let holder = Running::start(std::env::current_exe().unwrap(), &["wait", "publish"]);
    let other = Running::start(waiting_program(), &[]);
    let lock = |pid: u32| {
        let record = json!({ "pid": pid, "host": hostname(), "since": since, "cwd": "D:/there", "command": "recorded", "parentPid": 4 }).to_string();
        pair.in_both(|runtime| fs::write(format!("{runtime}/publish.lock"), &record).unwrap());
    };
    lock(holder.pid());
    assert!(pair.step("a publish while another runs", Some(PUBLISH), &[]).stderr.contains("7 min ago"));
    assert_eq!(pair.step("a step back while another runs", Some(BACK), &["--back"]).code, 1);
    for (name, pid) in [("a lock whose holder is gone", DEAD_PID), ("a lock whose number another program has", other.pid())] {
        lock(pid);
        assert_eq!(pair.step(name, Some(PUBLISH), &[]).code, 0);
    }
}

fn prunes(place: &Place, pair: &Pair, shas: &mut Vec<String>) {
    for _ in 0..6 {
        shas.push(place.commit());
        pair.step("one more publish", Some(PUBLISH), &[]);
    }
    let [marked, dead_mark, named, broker, ..] = &shas[..] else { unreachable!() };
    pair.in_both(|runtime| {
        fs::create_dir_all(format!("{runtime}/.staging-abc1234-7")).unwrap();
        for (sha, pid) in [(marked, std::process::id()), (dead_mark, DEAD_PID)] {
            fs::create_dir_all(format!("{runtime}/{sha}/.in-use")).unwrap();
            fs::write(format!("{runtime}/{sha}/.in-use/{pid}"), "").unwrap();
        }
        for (at, sha) in shas.iter().enumerate() {
            age(&format!("{runtime}/{sha}"), 20 - u32::try_from(at).unwrap());
        }
    });
    let running = [&pair.ours, &pair.theirs].map(|runtime| Running::start(std::env::current_exe().unwrap(), &["wait", &format!("{runtime}/{named}/scripts/t.mjs")]));
    place.dir.write("proj/.ai/x", "");
    place.dir.write("proj/target/broker/broker.lock", &json!({ "pid": std::process::id(), "host": hostname(), "runtime": broker }).to_string());
    place.dir.write("registry.json", &json!({ "projects": { "proj": place.dir.path("proj") } }).to_string());
    let left = |name: &str| names(&pair.ours).into_iter().filter(|name| is_sealed_copy_name(name)).count().to_string() + " copies left after " + name;
    pair.step("a publish that deletes old copies", Some(PUBLISH), &[]);
    println!("      {}", left("it"));
    assert!([marked, named, broker].iter().all(|sha| fs::exists(format!("{}/{sha}", pair.ours)).unwrap()) && !fs::exists(format!("{}/{dead_mark}", pair.ours)).unwrap());
    drop(running);
    place.dir.write("registry.json", "{}");
    // This publisher deletes before it moves `current`, so with --keep 1 the copy that is left goes one publish later.
    let mut env = pair.env.clone();
    env.set("npm_lifecycle_event", PUBLISH);
    assert_eq!((pair.of_ours(&env, &["--keep", "1"]).code, pair.of_theirs(&env, &["--keep", "1"]).code), (0, 0));
    pair.step("the same with --keep 1 and nothing running", Some(PUBLISH), &["--keep", "1"]);
    println!("      {}", left("it"));
}

fn drift(place: &Place, pair: &Pair) {
    for (file, version) in [(".claude-plugin", "1.0.0"), (".codex-plugin", "1.0.1")] {
        place.write(&format!("{file}/plugin.json"), &json!({ "version": version }).to_string());
    }
    place.commit();
    assert_eq!(pair.step("manifests of two versions", Some(PUBLISH), &[]).code, 1);
    let install = |commit: &str| place.dir.write("home/.claude/plugins/installed_plugins.json", &json!({ "plugins": { "claude-kit@claude-kit": [{ "version": "1.0.0", "gitCommitSha": commit }] } }).to_string());
    place.write(".codex-plugin/plugin.json", &json!({ "version": "1.0.0" }).to_string());
    for count in 0..10 {
        place.write(&format!("skills/s{count}/SKILL.md"), "x");
    }
    install(&place.git(&["rev-parse", "HEAD"]));
    place.commit();
    assert_eq!(pair.step("text no session would get", Some(PUBLISH), &[]).code, 1);
    install("deadbeefdeadbeefdeadbeefdeadbeefdeadbeef");
    assert_eq!(pair.step("a plugin of an unknown commit", Some(PUBLISH), &[]).code, 0);
}

/// Copies a folder, its own links leading to the same place in the copy and all others to `modules`. Nothing is followed.
fn duplicate(from: &str, to: &str, roots: (&str, &str), modules: &str) {
    fs::create_dir_all(to).unwrap();
    for name in names(from) {
        let (source, target) = (format!("{from}/{name}"), format!("{to}/{name}"));
        if fs::read_link(&source).is_ok() {
            let leads = jspath::realpath(&source).and_then(|real| real.strip_prefix(roots.0).map(|below| format!("{}{below}", roots.1)));
            make(&target, &leads.unwrap_or_else(|| modules.to_string())).unwrap();
        } else if Path::new(&source).is_dir() {
            duplicate(&source, &target, roots, modules);
        } else {
            fs::copy(&source, &target).unwrap();
        }
    }
}

/// The second round, on copies of the runtime folder `real`.
fn on_copies_of(real: &str) {
    let place = Place::new("publish-real");
    let real = jspath::realpath(real).unwrap();
    let current = jspath::realpath(&format!("{real}/current")).unwrap();
    let previous = fs::read_to_string(format!("{real}/previous")).unwrap();
    let before = (names(&real), current.clone(), previous.clone());
    let changed = |sha: &String| fs::metadata(format!("{real}/{sha}")).unwrap().modified().unwrap();
    let mut shas: Vec<String> = names(&real).into_iter().filter(|name| is_sealed_copy_name(name)).collect();
    shas.sort_by_key(changed);
    let kept = [jspath::basename(jspath::Style::native(), &current), previous.trim()];
    shas = shas.iter().filter(|sha| !kept.contains(&sha.as_str())).take(2).cloned().chain(kept.map(str::to_string)).collect();
    println!("copies of {}", shas.join(", "));

    let modules = folder(&place, "modules");
    fs::write(format!("{modules}/kept"), "x").unwrap();
    let mut env = place.env.clone();
    if let Some(home) = Env::from_process().get("HOME") {
        env.set("HOME", home);
    }
    stand_in_for_cargo(&place, &mut env);
    let pair = Pair { repo: jspath::realpath(KIT).unwrap(), env, ours: folder(&place, "ours"), theirs: folder(&place, "theirs") };
    pair.in_both(|runtime| {
        fs::create_dir_all(format!("{runtime}/cache")).unwrap();
        for (at, sha) in shas.iter().enumerate() {
            duplicate(&format!("{real}/{sha}"), &format!("{runtime}/{sha}"), (&real, runtime), &modules);
            // Every one is old enough to go, the two oldest first.
            age(&format!("{runtime}/{sha}"), 20 - u32::try_from(at).unwrap());
        }
        make(&format!("{runtime}/current"), &format!("{runtime}/{}", kept[0])).unwrap();
        fs::write(format!("{runtime}/previous"), &previous).unwrap();
    });
    for (name, script, args) in [
        ("HEAD into a copy of the real folder", PUBLISH, &["--keep", "2"][..]),
        ("a step back there", BACK, &["--back"]),
        ("a step forward there", BACK, &["--back"]),
    ] {
        let answer = pair.step(name, Some(script), args);
        println!("      {}{}", answer.stdout, answer.stderr);
        assert_eq!(answer.code, 0);
        println!("      copies there: {}", names(&pair.ours).into_iter().filter(|name| is_sealed_copy_name(name)).collect::<Vec<_>>().join(", "));
    }
    assert!(fs::exists(format!("{modules}/kept")).unwrap(), "nothing is deleted through a link of a copy");
    let after = (names(&real), jspath::realpath(&format!("{real}/current")).unwrap(), fs::read_to_string(format!("{real}/previous")).unwrap());
    // An ordinary publish of this machine may run meanwhile: it adds a copy, moves `current`, and has a lock and a folder it fills.
    let lacks = |names: &[String], others: &[String]| names.iter().filter(|name| is_sealed_copy_name(name) && !others.contains(name)).cloned().collect::<Vec<_>>();
    let (added, gone) = (lacks(&after.0, &before.0), lacks(&before.0, &after.0));
    println!("      the real folder: copies added by others {added:?}, gone {gone:?}");
    assert!(gone.is_empty() && (!added.is_empty() || (&before.1, &before.2) == (&after.1, &after.2)), "the real folder is as it was");
    let there = names(&pair.ours);
    assert!(shas[..2].iter().all(|sha| !there.contains(sha)), "the two oldest copies are deleted");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("build") => return stand_in(&args),
        Some("run") => return stand_in_for_page(&args),
        Some("wait") => {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            return;
        }
        _ => {}
    }
    if !Path::new(KIT).join("scripts/runtime-publish.mjs").exists() || Command::new("node").arg("--version").output().is_err() {
        println!("skipped: the script is gone, or this machine has no Node");
        return;
    }
    match std::env::var(COPY_OF) {
        Ok(real) => on_copies_of(&real),
        Err(_) => whole_life(&mut Place::new("publish-beside")),
    }
    println!("test result: ok");
}
