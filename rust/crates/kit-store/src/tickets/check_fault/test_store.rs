//! A test run files only into a store it names: unnamed, the filer takes the machine registry's, the real one.

use std::path::Path;

use kit_base::Env;

/// Set by `hooks/lib/under-test.mjs` on every process a test file starts.
const MARK: &str = "CLAUDE_KIT_UNDER_TEST";
const NAMES: [&str; 2] = ["CLAUDE_KIT_BUG_STORE", "CLAUDE_KIT_REGISTRY"];
/// Where cargo puts a test binary.
const TEST_BINARIES: &str = "deps";

fn under_test_runner(env: &Env) -> bool {
    let cargo_test = || std::env::current_exe().ok().is_some_and(|exe| exe.parent().and_then(Path::file_name).is_some_and(|dir| dir == TEST_BINARIES));
    env.non_empty(MARK).is_some() || cargo_test()
}

/// Whether this is a test run that names no store for its filings.
pub fn is_storeless_test(env: &Env) -> bool {
    under_test_runner(env) && NAMES.iter().all(|name| env.non_empty(name).is_none())
}

/// [`is_storeless_test`], said on stderr.
pub(super) fn refused(env: &Env) -> bool {
    let refused = is_storeless_test(env);
    if refused {
        eprintln!("check fault: nothing filed, this test run names no throwaway store. Set {} or {} to a fixture.", NAMES[0], NAMES[1]);
    }
    refused
}
