//! What makes a command that usually only reads write a file or run a program (KIT-D217: stricter than
//! hooks/lib/inert-command.mjs). The words come from the raw-text rule (plain_words), redirect targets aside.

use super::reader_options::{operands, RG, SORT, TREE, UNIQ};
use super::sed_script::sed_writes;

/// True when the arguments of the reader `leader` make it write a file or run a program.
pub(super) fn writes_or_runs(leader: &str, args: &[String]) -> bool {
    match leader.to_ascii_lowercase().as_str() {
        // `/O file` is the output switch of the Windows sort.
        "sort" => operands(args, &SORT).is_none_or(|files| files.iter().any(|f| f.eq_ignore_ascii_case("/o"))),
        // uniq writes its second operand, and a glob or a variable may stand for two.
        "uniq" => operands(args, &UNIQ)
            .is_none_or(|files| files.len() > 1 || files.iter().any(|f| f.contains(['*', '?', '{', '$']))),
        "tree" => operands(args, &TREE).is_none(),
        "rg" => operands(args, &RG).is_none(),
        "sed" => sed_writes(args),
        _ => false,
    }
}
