//! A compile that failed, noted as it ends and while its sources are still closed: the broken-crate mark, and for a library
//! the failure itself. A queued build with the same features would only repeat it while the mark stands and no source in
//! the failed build's scope has been written since: at its grant it lets its cores go and waits for such a write, within
//! its limit. A writer that may have broken the crate is told at once.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use hook_file_rules::broken_crates::{errors, judged, mark_broken, package_crates, Failure, Markers, Writers};
use hook_file_rules::crate_checks::error_files;
use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_base::jspath::{self, Style};
use kit_base::{local_files, paths};
use kit_broker::slots::admitted_edit::marks_in;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_broker::slots::write_window::Place;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::frameworks::check_roots::check_trees;
use kit_store::tool_writes::hash_of;
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::{json, Value};

use crate::edits_first::written_since;
use crate::machine::now_ms;

const DIR: &str = "known-breaks";
/// A failure whose cure is no source write, such as a file a macro reads, stops nothing after this long.
const STANDS_MS: i64 = 10 * 60 * 1000;
/// How often a waiting build looks whether the failed sources have been written.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// An error of code generation, which a check of the same sources does not reach.
const ONLY_A_BUILD_SEES: &str = "error[E0080]";
const FLAGS: [&str; 4] = ["--release", "-r", "--all-features", "--no-default-features"];
const VALUED: [&str; 4] = ["--features", "-F", "--profile", "--target"];
const FLAG_ENVS: [&str; 2] = ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"];

/// What of a call decides which code the compiler sees.
pub fn flags_of(args: &[String], at: Place) -> Vec<String> {
    let mut found = Vec::new();
    let mut words = args.iter().take_while(|word| *word != "--");
    while let Some(word) = words.next() {
        if VALUED.contains(&word.as_str()) {
            found.push(format!("{word}={}", words.next().map_or("", String::as_str)));
        } else if FLAGS.contains(&word.as_str()) || VALUED.iter().any(|flag| word.starts_with(&format!("{flag}="))) {
            found.push(word.clone());
        }
    }
    found.extend(FLAG_ENVS.iter().filter_map(|name| at.env.non_empty(name).map(|value| format!("{name}={value}"))));
    found.sort();
    found
}

fn breaks_dir(at: Place) -> String {
    jspath::join(Style::native(), &[&slot_dir(at.env), DIR])
}

/// Notes the failed compile of `scope` that started at `began_ms` and said `output`. The record is dated from that start,
/// since a shell or git may write a source while cargo reads.
pub fn note(scope: &[String], flags: &[String], writer: &str, output: &str, began_ms: i64, now_ms: i64, at: Place) {
    let (files, crates) = judged(output, scope, error_files(output, at.cwd), package_crates(output, scope, at.cwd));
    if files.is_empty() {
        return;
    }
    let env = at.env;
    let root = paths::git_root(at.cwd, env);
    let turns = TurnStore { dir: state_dir(env, None), uid: None, dry_run: false };
    let holders = Holders { dir: holders_dir(env) };
    let trees = check_trees(&root, env);
    let tree_of = |file: &str| paths::git_root_of_file(file, env);
    let checker = Some(writer).filter(|writer| !writer.is_empty());
    let failure = Failure { output, files: &files, crates: &crates, scope, checker, trees: &trees, tree_of: &tree_of, now_ms };
    mark_broken(&Markers::of(env), &failure, &Writers { turns: &turns, holders: &holders, env });
    // Only a library's failure is repeated by every build that compiles the crate.
    let of_libraries: Vec<&str> = output.lines().filter(|line| line.contains("(lib)")).collect();
    let libraries = package_crates(&of_libraries.join("\n"), scope, at.cwd);
    let said = errors(output);
    let repeats = said.iter().any(|error| error.contains("error[E")) && !said.iter().any(|error| error.contains(ONLY_A_BUILD_SEES));
    if libraries.is_empty() || !repeats {
        return;
    }
    let name = format!("{}.json", hash_of([libraries.join("|"), flags.join("|")].join("|").as_bytes()));
    let record = json!({ "crates": libraries, "flags": flags, "scope": scope, "at": began_ms, "errors": said, "writer": writer });
    let dir = breaks_dir(at);
    // Without the record a later build compiles and fails by itself.
    let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(jspath::join(Style::native(), &[&dir, &name]), record.to_string()));
}

fn texts(record: &Value, key: &str) -> Vec<String> {
    record[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn newer(path: &Path, since_ms: i64) -> bool {
    let at = path.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    at.is_some_and(|at| at.as_millis() as i64 > since_ms)
}

/// Whether a source some module reaches, a manifest or a lock file has been written since. A write that keeps the file's
/// old time is not seen.
pub(crate) fn changed(scope: &[String], crates: &[String], since_ms: i64) -> bool {
    let sources = scope.iter().filter(|entry| !entry.starts_with('!')).map(Path::new);
    let manifests = crates.iter().flat_map(|dir| Path::new(dir).ancestors()).flat_map(|dir| [dir.join("Cargo.toml"), dir.join("Cargo.lock")]);
    let read = |file: &Path| !is_unreachable_source(&file.to_string_lossy());
    sources.into_iter().any(|path| if path.is_file() { newer(path, since_ms) } else { written_since(path, since_ms, &read) })
        || manifests.into_iter().any(|file| newer(&file, since_ms))
}

/// A failure a build would only repeat.
pub struct Known {
    /// What the build is told in place of compiling.
    pub said: String,
    /// The asking writer may have broken it, so the fix is its own to make and it is not kept waiting.
    pub own: bool,
}

/// Blocks while a failure another writer's source made stands for `scope`; false when it still does at `until_ms`.
pub fn await_write(scope: &[String], flags: &[String], writer: &str, until_ms: i64, at: Place) -> bool {
    while standing(scope, flags, writer, now_ms(), at).is_some() {
        if now_ms() >= until_ms {
            return false;
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    true
}

/// The failure that stands for a build of `scope`, `None` when it may give another answer.
pub fn standing(scope: &[String], flags: &[String], writer: &str, now_ms: i64, at: Place) -> Option<Known> {
    let mut entries = local_files::entries(&breaks_dir(at)).ok()?;
    let in_new: Vec<&str> = scope.iter().map(String::as_str).collect();
    // An edit on its way has not been written yet.
    if marks_in(&in_new, now_ms, at).map_or(true, |marks| !marks.is_empty()) {
        return None;
    }
    let marks = Markers::of(at.env).broken_in(scope, now_ms);
    let marked: Vec<&String> = marks.iter().map(|mark| &mark.crate_dir).collect();
    entries.find_map(|entry| {
        let record: Value = serde_json::from_slice(&local_files::read(&entry.path().to_string_lossy()).ok()?).ok()?;
        let (crates, took) = (texts(&record, "crates"), record["at"].as_i64()?);
        let compiles = |dir: &String| in_scope(&jspath::join(Style::native(), &[dir, "src", "lib.rs"]), &in_new);
        let same = now_ms - took < STANDS_MS && texts(&record, "flags") == flags && crates.iter().all(|dir| marked.contains(&dir) && compiles(dir));
        let own = writer.is_empty()
            || record["writer"].as_str() == Some(writer)
            || marks.iter().any(|mark| crates.contains(&mark.crate_dir) && mark.names(writer));
        (same && !changed(&texts(&record, "scope"), &crates, took)).then(|| Known {
            said: format!(
                "[build-budget] not compiled: {} failed {} s ago and no source it read has been written since. Its errors:\n{}\nerror: could not compile, as before",
                crates.join(", "),
                (now_ms - took) / 1000,
                texts(&record, "errors").join("\n")
            ),
            own,
        })
    })
}
