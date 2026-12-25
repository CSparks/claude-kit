//! Is a path inside a repo's frozen legacy folder? The path counts under its spelling and under its real path, so an
//! alias outside the folder that points into it is frozen too.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::shell_segments::to_path;

fn within(root: &str, abs: &str) -> Option<String> {
    let style = Style::native();
    let rel = jspath::slashed(&jspath::relative(style, root, abs));
    (!rel.is_empty() && !rel.starts_with("..") && !jspath::is_absolute(style, &rel)).then_some(rel)
}

/// The real path of `abs`: the nearest existing folder resolved, with the part that does not exist yet appended.
pub fn realish(abs: &str) -> String {
    let style = Style::native();
    let mut at = abs.to_string();
    let mut unborn = Vec::new();
    while !Path::new(&at).exists() {
        let parent = jspath::dirname(style, &at);
        if parent == at {
            break;
        }
        unborn.push(jspath::basename(style, &at).to_string());
        at = parent;
    }
    let mut real = jspath::realpath(&at).unwrap_or(at);
    while let Some(name) = unborn.pop() {
        real = jspath::join(style, &[&real, &name]);
    }
    real
}

/// True when `path`, resolved against `root`, is the folder `dir` or below it.
pub fn under_legacy(root: &str, dir: &str, path: &str, env: &Env) -> bool {
    if root.is_empty() || dir.is_empty() || path.is_empty() {
        return false;
    }
    let style = Style::native();
    let top = jspath::resolve(style, root, &["."]);
    let abs = jspath::resolve(style, root, &[&jspath::slashed(&to_path(path, env))]);
    let legacy = dir.to_lowercase();
    [within(&top, &abs), within(&realish(&top), &realish(&abs))].into_iter().flatten().any(|rel| {
        let rel = rel.to_lowercase();
        rel == legacy || rel.strip_prefix(&legacy).is_some_and(|rest| rest.starts_with('/'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn the_folder_and_what_is_below_it_are_frozen() {
        let temp = TempDir::new("legacy");
        temp.write("legacy/a.js", "x");
        let (root, env) = (temp.path(""), Env::from_process());
        assert!(under_legacy(&root, "legacy", &temp.path("legacy/a.js"), &env));
        assert!(under_legacy(&root, "legacy", &temp.path("LEGACY/new.js"), &env));
        assert!(!under_legacy(&root, "legacy", &temp.path("legacy-two/a.js"), &env));
        assert!(!under_legacy(&root, "", &temp.path("legacy/a.js"), &env));
    }
}
