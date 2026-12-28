//! The one build that may stand beside a read: plain cargo through the kit's own prefix.

use super::lex::{Command, Join, Part};

const SUBCOMMANDS: &[&str] = &["build", "check", "clippy", "test"];
const ALONE: &[&str] = &[
    "--all-features", "--all-targets", "--bins", "--examples", "--lib", "--locked", "--no-default-features", "--no-run", "--offline",
    "--quiet", "--release", "--tests", "--workspace", "-q",
];
const TAKES: &[&str] = &["--bin", "--example", "--features", "--jobs", "--manifest-path", "--message-format", "--package", "--test", "-j", "-p"];
/// After `--`: what a test binary takes, and the lint levels clippy takes.
const TEST_ALONE: &[&str] = &["--exact", "--nocapture"];
const TEST_TAKES: &[&str] = &["--skip"];
const LINTS: &[&str] = &["-A", "-D", "-W"];

/// `cargo build`, `check`, `test` or `clippy` with listed options.
pub fn plain_cargo(args: &[String]) -> bool {
    let Some((sub, rest)) = args.split_first() else { return false };
    let (mut rest, mut past) = (rest.iter(), false);
    while let Some(arg) = rest.next() {
        let arg = arg.as_str();
        let (alone, takes) = match (past, sub.as_str()) {
            (false, _) => (ALONE, TAKES),
            (true, "clippy") => (&[] as &[&str], LINTS),
            (true, _) => (TEST_ALONE, TEST_TAKES),
        };
        let known = if arg == "--" && !past {
            past = true;
            true
        } else if takes.contains(&arg) {
            rest.next().is_some_and(|value| !value.starts_with('-'))
        } else {
            // A bare word is the name filter of a test.
            alone.contains(&arg) || (sub == "test" && !arg.starts_with('-') && !arg.starts_with('+'))
        };
        if !known {
            return false;
        }
    }
    SUBCOMMANDS.contains(&sub.as_str())
}

/// A path with forward slashes in lower case, the MSYS form `/c/…` as `c:/…`.
fn folder(path: &str) -> String {
    let path = path.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let mut parts = path.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(""), Some(drive), Some(rest)) if drive.len() == 1 => format!("{drive}:/{rest}"),
        _ => path,
    }
}

/// The kit's own folder or a published runtime under `home`.
fn runtime(path: &str, kit_root: &str, home: &str) -> bool {
    let path = folder(path);
    let published = (!home.is_empty())
        .then(|| path.strip_prefix(&format!("{}/.claude/claude-kit-runtime/", folder(home))))
        .flatten()
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()));
    published || (!kit_root.is_empty() && path == folder(kit_root))
}

/// The word after `export` of a command closed by `;`, None for any other command.
fn exported(command: &Command) -> Option<&[Part]> {
    let [export, word] = command.words.as_slice() else { return None };
    (export.literal().as_deref() == Some("export") && command.after == Some(Join::Then)).then_some(&word.parts)
}

/// The two commands that put the build shims first on the path: the writer's name, then `PATH`.
pub fn is_prefix(writer: &Command, path: &Command, kit_root: &str, home: &str) -> bool {
    let named = matches!(exported(writer), Some([Part::Text(word)]) if word
        .strip_prefix("CLAUDE_KIT_BUILD_WRITER=")
        .is_some_and(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || "|_.-".contains(c))));
    let shimmed = matches!(exported(path), Some([Part::Text(head), Part::Var { name, .. }]) if name == "PATH" && head
        .strip_prefix("PATH=")
        .and_then(|value| value.strip_suffix("/bin/build-shims:"))
        .is_some_and(|root| runtime(root, kit_root, home)));
    named && shimmed && matches!(writer.before, None | Some(Join::Then))
}
