//! The restore form of the delete rule (hooks/lib/delete-guidance.mjs).

pub const RESTORE_TREE_FORM: &str = "`restore-tree <rev> <dir> ...` puts directories as <rev> had them and removes the files <rev> lacks; `restore-tree --back <dir> ...` returns them to HEAD";
