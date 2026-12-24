//! A Windows 8.3 short path names the same file as its long form.

use std::path::Path;

use crate::jspath::{realpath, slashed};

fn has_short_name(path: &str) -> bool {
    path.as_bytes().windows(2).any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit())
}

/// The slashed path with short names expanded through its nearest existing ancestor; unchanged when it holds none or
/// cannot be resolved.
pub fn expand_short_names(path: &str) -> String {
    if !has_short_name(path) {
        return path.to_string();
    }
    let mut head = path;
    let mut tail: Vec<&str> = Vec::new();
    while !head.is_empty() && !Path::new(head).exists() {
        let Some(cut) = head.rfind('/').filter(|&cut| cut > 0) else { return path.to_string() };
        tail.insert(0, &head[cut + 1..]);
        head = &head[..cut];
    }
    match realpath(head) {
        Some(real) => std::iter::once(slashed(&real)).chain(tail.into_iter().map(str::to_string)).collect::<Vec<_>>().join("/"),
        None => path.to_string(),
    }
}
