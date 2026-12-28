//! The one build that may stand beside a read: plain cargo through the kit's own prefix.

const WRITER: &str = "export CLAUDE_KIT_BUILD_WRITER='";
const PATH: &str = "'; export PATH=\"";
const SHIMS: &str = "/bin/build-shims:$PATH\";";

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

/// What follows the two exports that put the build shims first on the path, compared as exact text.
pub fn past_prefix<'a>(line: &'a str, kit_root: &str, home: &str) -> Option<&'a str> {
    let (writer, rest) = line.strip_prefix(WRITER)?.split_once(PATH)?;
    let (root, rest) = rest.split_once(SHIMS)?;
    let named = writer.chars().all(|c| c.is_ascii_alphanumeric() || "|_.-".contains(c));
    (named && runtime(root, kit_root, home)).then_some(rest)
}
