//! What a subagent does instead of the shell forms the gates refuse (hooks/lib/agent-gate-guide.mjs).

/// `shimmedCommand(command, "Bash", undefined, writer)` of hooks/lib/build-wrap.mjs, which lives above this crate.
pub type Shim<'a> = &'a dyn Fn(&str, &str) -> String;

pub const DECISION_SEARCH_STEP: &str = "q gates question --check-text \"<q>\"";

pub const REPLACEMENT_TITLE: &str = "=== REFUSED SHELL SEARCH OR READ? CALL THIS INSTEAD (one line per intent) ===";

pub const REPLACEMENT_TABLE: [&str; 4] = [
    "- A pattern in ONE named file: `q code <text> --dir <file>` (q scans any file, indexed or not); never a shell grep, rg, awk or sed.",
    "- An excerpt of ONE named file or saved log: the Read tool, file_path, offset and limit; inside a shell command `q lines <file> --range A-B` (-N: the last N); never head, tail, sed -n or cat.",
    "- A saved run output under target/: `builds --result <run id>` (exit, time, output tail), or the Read tool with offset and limit on that file.",
    "- A tree, directory or glob: `q code <text>`, `q sym <name>`, `q file <glob>`; a work-store item (.ai): `q show <id>`.",
];

pub const BASELINE_ROUTE: [&str; 5] = [
    "A baseline (does it fail without my change?) is never a stash of the shared tree:",
    "  1. take it before your first edit, or read the number the last commit message or the ticket Notes already records;",
    "  2. read the old code with `git show HEAD:<path>` (a read);",
    "  3. stash only files you wrote: `git stash push -m <note> -- <each file you wrote>`, run the check, `git stash pop` (a bare stash, a directory or a glob is refused while another writer is live);",
    "  4. otherwise raise it to the coordinator, who runs it when no other writer is live.",
];

pub const TEST_STATUS_FORM: &str = "set -o pipefail; node hooks/<name>.test.mjs 2>&1 | grep -E 'FAIL|failed'; echo \"exit=$?\"";

pub const PROBE_ROUTE: &str = "A probe that runs a kit hook goes in a named test file (`hooks/<name>.test.mjs`, using `hook()` of test-harness.mjs; delete a temporary one after), never a scratch script: check hook-entry-run refuses that.";

pub const BUILD_AND_MEASURE_FORM: &str = "cargo build --release && <measure command>";

pub fn replacement_table_text() -> String {
    todo!()
}

pub fn conflict_and_size_line() -> String {
    todo!()
}

pub fn build_routes() -> Vec<String> {
    todo!()
}

/// The lines handed to a subagent at start.
pub fn gate_guide() -> Vec<String> {
    todo!()
}

pub fn builds_run_line(writer: &str, shim: Shim) -> String {
    todo!()
}

pub fn build_prefix_line(writer: &str, shim: Shim) -> String {
    todo!()
}

pub fn cargo_call_line(writer: &str, shim: Shim) -> String {
    todo!()
}

/// The Read offset and limit a head, tail, sed -n or awk line read asked for.
pub fn read_range(text: &str, file: &str) -> Option<String> {
    todo!()
}

/// The `q lines --range` value of the same read; "A-B" when unknown.
pub fn lines_range(text: &str) -> String {
    todo!()
}

pub fn use_search(exact: &str, log: bool) -> String {
    todo!()
}

pub fn use_read(file: &str, texts: &[&str], log: bool) -> String {
    todo!()
}

pub fn use_tree(exact: Option<&str>, q: &str) -> String {
    todo!()
}

pub fn use_store(show: Option<&str>, fts: Option<&str>, q: &str) -> String {
    todo!()
}

pub fn use_run_result() -> &'static str {
    todo!()
}

pub fn write_tool_line(path: &str) -> String {
    todo!()
}

pub fn edit_tool_line(path: &str) -> String {
    todo!()
}
