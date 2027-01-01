//! A link that failed on stale incremental units. The build runner clears them while it holds the folder
//! ([`kit_build::stale_link`]); nothing is deleted here. Where it says that it did, the command is worth one more run.

use kit_build::stale_link::{asks_again, FAILED};

/// What is noted of a run whose output is `log` before its command runs once more; `None` when it does not.
pub fn retry_note(log: &str) -> Option<String> {
    asks_again(log).then(|| format!("{FAILED}: the build runner cleared the stale units, and the command was retried once"))
}

#[cfg(test)]
mod tests {
    use kit_build::stale_link::SEND_AGAIN;

    use super::*;

    const LINKER: &str = "error: linking with `rust-lld.exe` failed: exit code: 1\nrust-lld: error: undefined symbol: anon.0a1b.7.llvm.99\n>>> librg_core-0123456789abcdef.rlib(x)\nerror: could not compile `the-game` (bin)";

    #[test]
    fn a_command_runs_again_only_after_the_runner_has_cleared() {
        let after = |said: &str| retry_note(&format!("{LINKER}\n[build-budget] {FAILED}: {said}\n"));
        assert!(after(&format!("Cleared 2 incremental unit(s). {SEND_AGAIN}")).is_some_and(|note| note.contains("retried once")));
        assert_eq!(after("nothing was cleared: another cargo uses the folder."), None);
        assert_eq!(retry_note(LINKER), None, "no runner cleared anything");
    }
}
