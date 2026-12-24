//! What counts as a hand-authored source path, shared by the shell write scan and move-lines.

use kit_base::jspath::{normalize, Style};
use kit_base::short_names::expand_short_names;
use kit_base::Env;

use crate::shell_segments::to_path;

/// The source file extensions, as a regex alternation body.
pub const SOURCE_EXT: &str =
    "rs|js|mjs|cjs|jsx|ts|tsx|vue|svelte|py|go|java|kt|swift|c|h|cc|cpp|hpp|cs|rb|php|sh|bash|ps1|lua|sql|wgsl|glsl|rhai|css|scss";
const GENERATED_DIRS: [&str; 5] = ["target", "node_modules", "dist", "build", ".git"];

/// The path with forward slashes.
pub fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

fn in_generated_dir(path: &str) -> bool {
    let mut parts = path.split('/');
    // The last part is the file itself, not a directory.
    parts.next_back();
    parts.any(|part| GENERATED_DIRS.contains(&part))
}

/// The path with forward slashes and its `.` and `..` resolved, so a climb out of a folder is not read as inside it.
fn climbed(path: &str) -> String {
    if path.is_empty() { String::new() } else { normalize(Style::Posix, &slashed(path)) }
}

/// A path under a build-output or vendored directory: nothing hand-authored lives there.
pub fn is_generated_path(path: &str, env: &Env) -> bool {
    in_generated_dir(&climbed(&to_path(path, env)))
}

/// A path under the temp directory or /tmp, in either spelling of a Windows path; a `..` climb is resolved first.
pub fn is_temp_path(path: &str, env: &Env) -> bool {
    let p = normalize(Style::Posix, &expand_short_names(&slashed(&to_path(path, env))));
    let temp = expand_short_names(&slashed(&env.temp_dir())).to_lowercase();
    p.to_lowercase().starts_with(&format!("{temp}/")) || p.starts_with("/tmp/") || p.starts_with("/private/tmp/")
}

/// A hand-authored source path: not temp, build output or a vendored tree.
pub fn is_source_path(path: &str, env: &Env) -> bool {
    let p = climbed(&expand_short_names(&slashed(&to_path(path, env))));
    let source = p.rsplit_once('.').is_some_and(|(_, ext)| SOURCE_EXT.split('|').any(|e| ext.eq_ignore_ascii_case(e)));
    source && !in_generated_dir(&p) && !p.starts_with("/dev/") && !is_temp_path(&p, env)
}
