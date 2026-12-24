//! Reads the kit's data from the registered checkout's committed HEAD while the code stays in the published runtime
//! (scripts/kit-data.mjs). Nothing is cached: a resident process must see a new commit.

use std::path::Path;

use kit_base::jspath::{self, Style};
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

/// `rel` under `kit_root`, taken from the checkout's HEAD when `kit_root` is the sealed runtime, else read as a file.
pub fn read_committed(code_root: &str, kit_root: &str, rel: &[&str], checkout: &str, env: &Env) -> std::io::Result<String> {
    if sealed(code_root) && resolve(kit_root) == resolve(code_root) && has_git(checkout) {
        let shown = exec::git_try(&["-C", checkout, "show", &format!("HEAD:{}", rel.join("/"))], checkout, env);
        if shown.ok {
            return Ok(shown.out);
        }
    }
    let mut parts = vec![kit_root];
    parts.extend_from_slice(rel);
    let bytes = std::fs::read(jspath::join(Style::native(), &parts))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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
