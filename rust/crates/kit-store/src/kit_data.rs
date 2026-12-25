//! Reads the kit's data from the registered checkout's committed HEAD while the code stays in the published runtime
//! (scripts/kit-data.mjs). A text is kept no longer than its commit or its file stands.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use kit_base::file_memo::shared_text;
use kit_base::jspath::{self, Style};
use kit_base::repo_fs::head_commit;
use kit_base::{exec, Env};

use crate::js::pattern;
use crate::registry::{read_registry, registry_path};

const KIT_PROJECT: &str = "claude-kit";

fn resolve(path: &str) -> String {
    jspath::resolve(Style::native(), path, &[])
}

fn sealed(code_root: &str) -> bool {
    pattern!(r"^[0-9a-f]{7,40}$").is_match(jspath::basename(Style::native(), code_root))
}

fn has_git(checkout: &str) -> bool {
    !checkout.is_empty() && Path::new(&jspath::join(Style::native(), &[checkout, ".git"])).exists()
}

/// A file as the checkout's HEAD holds it, `None` when git cannot show it. Git is asked once per commit.
fn at_head(checkout: &str, rel: &str, env: &Env) -> Option<String> {
    static SHOWN: LazyLock<Mutex<HashMap<String, (String, String)>>> = LazyLock::new(Mutex::default);
    let shown = || SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let (key, head) = (format!("{checkout}\0{rel}"), head_commit(checkout));
    if let Some((_, text)) = shown().get(&key).filter(|(at, _)| *at == head && !head.is_empty()) {
        return Some(text.clone());
    }
    let commit = if head.is_empty() { "HEAD" } else { &head };
    let ran = exec::git_try(&["-C", checkout, "show", &format!("{commit}:{rel}")], checkout, env);
    ran.ok.then(|| {
        shown().insert(key, (head, ran.out.clone()));
        ran.out
    })
}

/// `rel` under `kit_root`, taken from the checkout's HEAD when `kit_root` is the sealed runtime, else read as a file.
pub fn read_committed(code_root: &str, kit_root: &str, rel: &[&str], checkout: &str, env: &Env) -> std::io::Result<String> {
    if sealed(code_root) && resolve(kit_root) == resolve(code_root) && has_git(checkout) {
        if let Some(text) = at_head(checkout, &rel.join("/"), env) {
            return Ok(text);
        }
    }
    let mut parts = vec![kit_root];
    parts.extend_from_slice(rel);
    let file = jspath::join(Style::native(), &parts);
    match shared_text(&file, env) {
        Some(text) => Ok(text.to_string()),
        // Read once more for the error itself.
        None => std::fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

/// Where a data writer writes: the registered checkout when `kit_root` is the sealed runtime, else `kit_root`.
pub fn write_root_for(code_root: &str, kit_root: &str, checkout: &str) -> String {
    let is_sealed = sealed(code_root) && resolve(kit_root) == resolve(code_root);
    if is_sealed && has_git(checkout) { checkout } else { kit_root }.to_string()
}

/// The registered claude-kit checkout; empty when a test names its own ladder root.
fn checkout(env: &Env) -> String {
    if env.non_empty("CLAUDE_KIT_LADDER_ROOT").is_some() {
        return String::new();
    }
    read_registry(&registry_path(env)).project(KIT_PROJECT).unwrap_or("").to_string()
}

pub fn kit_data_write_root(code_root: &str, kit_root: &str, env: &Env) -> String {
    write_root_for(code_root, kit_root, &checkout(env))
}

/// The text of `rel`; `code_root` is the kit folder this program runs from.
pub fn kit_data_text(code_root: &str, kit_root: &str, rel: &[&str], env: &Env) -> std::io::Result<String> {
    read_committed(code_root, kit_root, rel, &checkout(env), env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_committed_file_is_asked_for_once_per_commit_and_a_new_commit_is_seen() {
        let folder = std::env::temp_dir().join(format!("kit-data-{}", std::process::id()));
        let checkout = folder.join("checkout").to_string_lossy().into_owned();
        // A sealed runtime's folder is named after its commit.
        let runtime = folder.join("abcdef0").to_string_lossy().into_owned();
        std::fs::create_dir_all(&checkout).unwrap();
        let env = Env::from_process();
        let git = |args: &[&str]| {
            let ran = exec::git_try(&[&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false"], args].concat(), &checkout, &env);
            assert!(ran.ok, "{}", ran.out);
        };
        let commit = |text: &str| {
            std::fs::write(folder.join("checkout/table.yml"), text).unwrap();
            git(&["add", "-A"]);
            git(&["commit", "-qm", text]);
        };
        let read = |env: &Env| read_committed(&runtime, &runtime, &["table.yml"], &checkout, env).unwrap();
        git(&["init", "-q"]);
        commit("one");
        let first = env.for_event();
        assert_eq!((read(&first).trim(), read(&first).trim(), first.starts()), ("one", "one", 1));
        std::fs::write(folder.join("checkout/table.yml"), "not committed").unwrap();
        let second = env.for_event();
        assert_eq!((read(&second).trim(), second.starts()), ("one", 0));
        commit("two");
        assert_eq!(read(&env.for_event()).trim(), "two");
        let _ = std::fs::remove_dir_all(folder);
    }
}
