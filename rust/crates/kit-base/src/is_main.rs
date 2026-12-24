//! Whether two paths name one script, compared by real path, so a junction or link does not tell them apart.

use crate::jspath::realpath;

pub fn is_main(module_file: &str, started: &str) -> bool {
    !started.is_empty() && realpath(started).is_some_and(|real| Some(real) == realpath(module_file))
}
