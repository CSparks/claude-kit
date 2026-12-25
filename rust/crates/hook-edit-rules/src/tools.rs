//! Programs found by reading the folders of PATH. A found program is remembered under the PATH it was found on, so
//! each session's PATH is read for itself, and is looked at again before it is given out.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use kit_base::exec::node_cli;
use kit_base::jspath::{self, Style};
use kit_base::Env;

static FOUND: LazyLock<Mutex<HashMap<(String, String), String>>> = LazyLock::new(Mutex::default);

const WINDOWS_EXTENSIONS: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

fn search(name: &str, path: &str, windows: bool) -> Option<String> {
    let (separator, extensions): (char, &[&str]) = if windows { (';', &WINDOWS_EXTENSIONS) } else { (':', &[""]) };
    let style = if windows { Style::Win32 } else { Style::Posix };
    path.split(separator).map(|dir| dir.trim_matches('"')).filter(|dir| !dir.is_empty()).find_map(|dir| {
        let base = jspath::join(style, &[dir, name]);
        extensions.iter().map(|ext| format!("{base}{ext}")).find(|file| Path::new(file).is_file())
    })
}

/// The file `name` runs from on the session's PATH, `None` when PATH holds none.
pub fn find(name: &str, env: &Env) -> Option<String> {
    let path = env.get("PATH").unwrap_or("");
    let key = (path.to_string(), name.to_string());
    let remembered = FOUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key).cloned();
    if let Some(file) = remembered.filter(|file| Path::new(file).is_file()) {
        return Some(file);
    }
    let file = search(name, path, env.is_windows())?;
    FOUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key, file.clone());
    Some(file)
}

fn installed_under(tool: &str, dir: &str) -> bool {
    let style = Style::native();
    let mut at = dir.to_string();
    loop {
        if Path::new(&jspath::join(style, &[&at, "node_modules", tool, "package.json"])).is_file() {
            return true;
        }
        let parent = jspath::dirname(style, &at);
        if parent == at {
            return false;
        }
        at = parent;
    }
}

/// A Node tool's script, for `node <script>`: the install of `dir` or a folder above it, else the global one beside
/// the shim on PATH. kit-base resolves both from a folder holding it, so it starts nothing.
pub fn node_script(tool: &str, dir: &str, env: &Env) -> Option<String> {
    if installed_under(tool, dir) {
        return node_cli(tool, dir, env);
    }
    let shim = find(tool, env)?;
    if !env.is_windows() {
        return Some(shim);
    }
    let beside = jspath::dirname(Style::native(), &shim);
    installed_under(tool, &beside).then(|| node_cli(tool, &beside, env)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn a_program_and_a_node_tool_are_found_without_starting_anything() {
        let temp = TempDir::new("tools");
        let shim = temp.write(if cfg!(windows) { "bin/jscpd.cmd" } else { "bin/jscpd" }, "");
        temp.write("bin/node_modules/jscpd/package.json", r#"{"bin":{"jscpd":"run.js"}}"#);
        let mut env = Env::default();
        env.set("PATH", &temp.path("bin"));
        assert_eq!(find("jscpd", &env).map(|f| jspath::slashed(&f)), Some(jspath::slashed(&shim)));
        assert_eq!(find("absent", &env), None);
        let script = node_script("jscpd", &temp.path(""), &env).expect("a global install");
        assert!(!cfg!(windows) || script.ends_with("run.js"), "{script}");
        assert_eq!(env.starts(), 0);
    }
}
