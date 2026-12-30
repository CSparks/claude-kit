//! The published copies nobody may go back to: `rust/faulty-copies.json`, each sha with what is wrong with it. The
//! checkout holds the list, and each published copy the one of its commit.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

use crate::places::join;

const LIST: [&str; 2] = ["rust", "faulty-copies.json"];

/// The list of the checkout or published copy at `root`.
pub fn list_of(root: &str) -> String {
    join(&[root, LIST[0], LIST[1]])
}

/// What is wrong with the copy `sha`, as the list `file` says; one that is not there says nothing. A list that cannot be read
/// is an error: nobody can say then that the copy is sound.
pub fn fault_of(file: &str, sha: &str) -> Result<Option<String>, String> {
    let text = match fs::read_to_string(file) {
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
        read => read.map_err(|why| format!("{file} cannot be read: {why}"))?,
    };
    let marked: BTreeMap<String, String> = serde_json::from_str(&text).map_err(|why| format!("{file} cannot be read: {why}"))?;
    // A short name has as many letters as the repository needed when it was made.
    let is_same = |name: &str| !name.is_empty() && (name.starts_with(sha) || sha.starts_with(name));
    Ok(marked.into_iter().find(|(name, _)| is_same(name)).map(|(_, fault)| fault))
}
