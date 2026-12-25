//! Commands that write, delete, install or run a script, and the scan that collects them.

pub mod delete_hits;
pub mod delete_operands;
pub mod git_calls;
pub mod in_place_edit;
pub mod inert_argument_functions;
pub mod install_owner;
pub mod merge_file_hits;
pub mod package_install;
pub mod printed_install;
pub mod printed_strings;
pub mod quoted_operands;
pub mod scan_types;
pub mod script_alias;
pub mod script_written_earlier;
pub mod shell_invocation;
pub mod shell_script_hits;
pub mod shell_write_scan;
pub mod shell_write_target;
pub mod ssh_local_host;
pub mod ssh_remote_mask;
pub mod test_pattern_mask;

/// A word of a segment and the UTF-16 index where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub w: String,
    pub at: usize,
}
