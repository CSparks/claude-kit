//! The cases of scripts/broker/shim-path.test.mjs and build-run.test.mjs that reach `find_real`, and agreement with the
//! JavaScript over one list of PATH orders.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_base::Env;
use serde_json::json;

use super::*;
use crate::builds::build_run;

static NEXT: AtomicU32 = AtomicU32::new(0);
const TOOLS: [&str; 3] = ["cargo", "cargo-nextest", "cargo-ndk"];

struct Layout {
    base: PathBuf,
    own: String,
    older: String,
    via_current: String,
    checkout: String,
    real: String,
}

impl Drop for Layout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn folder_with(dir: PathBuf) -> String {
    std::fs::create_dir_all(&dir).expect("folder");
    for tool in TOOLS {
        std::fs::write(dir.join(tool), "").expect("tool");
        std::fs::write(dir.join(format!("{tool}.cmd")), "").expect("tool");
    }
    text(&dir)
}

fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let done = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().expect("mklink");
        assert!(done.status.success(), "junction");
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link).expect("link");
}

fn layout() -> Layout {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let made = std::env::temp_dir().join(format!("kit-broker-shim-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&made).expect("base");
    let base = PathBuf::from(jspath::realpath(&text(&made)).expect("real base"));
    let rt = base.join("rt");
    let own = folder_with(rt.join("aaa1111").join("bin").join("build-shims"));
    let older = folder_with(rt.join("bbb2222").join("bin").join("build-shims"));
    link_folder(&rt.join("aaa1111"), &rt.join("current"));
    let via_current = text(&rt.join("current").join("bin").join("build-shims"));
    let checkout = folder_with(base.join("checkout").join("bin").join("build-shims"));
    let real = folder_with(base.join("cargo-home").join("bin"));
    Layout { base, own, older, via_current, checkout, real }
}

#[test]
fn a_published_copy_is_named_through_current_and_a_checkout_as_it_is() {
    let laid = layout();
    let runtime = laid.base.join("claude-kit-runtime");
    let copy = runtime.join("ccc3333");
    folder_with(copy.join("bin").join("build-shims"));
    let own = build_run::shim_dir(&text(&copy));
    assert!(own.ends_with("build-shims") && own.contains("ccc3333"), "no link yet: {own}");
    link_folder(&copy, &runtime.join("current"));
    let named = build_run::shim_dir(&text(&copy)).replace('\\', "/");
    assert!(named.ends_with("claude-kit-runtime/current/bin/build-shims"), "{named}");
    let checkout = build_run::shim_dir(&text(&laid.base.join("checkout")));
    assert!(!checkout.contains("current"), "{checkout}");
}

fn orders(items: &[String]) -> Vec<Vec<String>> {
    if items.len() < 2 {
        return vec![items.to_vec()];
    }
    (0..items.len())
        .flat_map(|at| {
            let mut rest = items.to_vec();
            let first = rest.remove(at);
            orders(&rest).into_iter().map(move |mut tail| {
                tail.insert(0, first.clone());
                tail
            })
        })
        .collect()
}

fn path_env(dirs: &[String]) -> Env {
    let delimiter = if cfg!(windows) { ";" } else { ":" };
    Env::from_pairs([("PATH", dirs.join(delimiter).as_str())])
}

fn holder(file: &str) -> String {
    jspath::realpath(&jspath::dirname(Style::native(), file)).expect("holder").to_lowercase()
}

#[test]
fn the_real_tool_is_found_wherever_the_shim_folders_stand_on_path() {
    let l = layout();
    let cwd = text(&l.base);
    let items = [l.own.clone(), l.older.clone(), l.via_current.clone(), l.checkout.clone(), l.real.clone()];
    for tool in TOOLS {
        for order in orders(&items) {
            let found = find_real(tool, &path_env(&order), Some(&l.own), &cwd).expect("found");
            assert_eq!(holder(&found), holder(&jspath::join(Style::native(), &[&l.real, tool])), "{tool} {order:?}");
        }
    }
}

#[test]
fn only_shim_folders_on_path_find_nothing() {
    let l = layout();
    let cwd = text(&l.base);
    for dirs in [vec![l.via_current.clone(), l.older.clone(), l.checkout.clone()], vec![l.own.clone(), l.via_current.clone()]] {
        assert_eq!(find_real("cargo", &path_env(&dirs), Some(&l.own), &cwd), None);
    }
}

#[test]
fn the_named_shim_folder_is_skipped_and_cargo_home_is_the_last_resort() {
    let l = layout();
    let cwd = text(&l.base);
    let plain = folder_with(l.base.join("plain"));
    assert_eq!(find_real("cargo", &path_env(std::slice::from_ref(&plain)), Some(&plain), &cwd), None);
    assert!(find_real("cargo", &path_env(std::slice::from_ref(&plain)), Some(&jspath::join(Style::native(), &[&plain, "elsewhere"])), &cwd).is_some());
    let mut env = path_env(&[]);
    env.set("CARGO_HOME", &text(&l.base.join("cargo-home")));
    assert!(build_run::find_real("cargo", &env, &text(&l.base.join("rt").join("aaa1111")), &cwd).is_some());
}

#[test]
fn it_agrees_with_the_javascript_over_one_list() {
    let l = layout();
    let cwd = text(&l.base);
    let items = [l.own.clone(), l.via_current.clone(), l.real.clone(), folder_with(l.base.join("plain"))];
    let delimiter = if cfg!(windows) { ";" } else { ":" };
    let mut cases = Vec::new();
    for order in orders(&items) {
        for own in [&l.own, &l.real] {
            cases.push(json!({ "path": order.join(delimiter), "own": own }));
        }
    }
    cases.push(json!({ "path": "", "own": l.own }));
    let module = jspath::slashed(&text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/broker/build-run.mjs")));
    // The first argument is a placeholder: a module path there would make the runner take itself for the program.
    let script = "const [, url, cases] = process.argv.slice(1); const { pathToFileURL } = await import('node:url'); \
        const { findReal } = await import(pathToFileURL(url)); \
        console.log(JSON.stringify(JSON.parse(cases).map((c) => findReal('cargo', { PATH: c.path }, c.own))));";
    let done = Command::new("node")
        .args(["--input-type=module", "-e", script, "list", &module,&serde_json::Value::Array(cases.clone()).to_string()])
        .current_dir(&cwd)
        .output()
        .expect("node");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let expected: Vec<Option<String>> = serde_json::from_slice(&done.stdout).expect("json");
    let actual: Vec<Option<String>> = cases
        .iter()
        .map(|c| {
            let env = Env::from_pairs([("PATH", c["path"].as_str().expect("path"))]);
            find_real("cargo", &env, c["own"].as_str(), &cwd)
        })
        .collect();
    assert_eq!(actual, expected);
}
