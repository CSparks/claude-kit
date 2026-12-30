//! What putting folders back to a revision does, worked out before anything changes. A byte that nothing in git could give
//! back is never overwritten or removed.

use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const OVERWRITE: &str = "uncommitted changes would be overwritten";
pub const DELETE: &str = "uncommitted changes would be deleted";
pub const STAGED: &str = "a staged change no commit holds would be discarded";

/// A file on disk inside the folders.
#[derive(Clone, Copy, Debug, Default)]
pub struct Found {
    /// Git lists it.
    pub is_tracked: bool,
    /// It holds the bytes the revision has for it.
    pub is_target: bool,
    /// Some reachable commit holds its bytes at its path.
    pub is_recoverable: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Files of the revision to write.
    pub write: Vec<String>,
    /// Files the revision lacks and history can give back.
    pub remove: Vec<String>,
    /// Untracked files no commit holds: new work, never touched.
    pub leave: Vec<String>,
    /// Files whose bytes would be lost, with the reason; one of them stops the run.
    pub refuse: Vec<(String, &'static str)>,
}

/// `target` holds the paths of the revision's files, `disk` what lies in the folders now.
pub fn plan<'a>(target: impl Iterator<Item = &'a String>, disk: &BTreeMap<String, Found>) -> Plan {
    let target: BTreeSet<&String> = target.collect();
    let mut plan = Plan::default();
    for path in &target {
        let path = (*path).clone();
        match disk.get(&path) {
            Some(found) if found.is_target => {}
            Some(found) if !found.is_recoverable => plan.refuse.push((path, OVERWRITE)),
            _ => plan.write.push(path),
        }
    }
    for (path, found) in disk.iter().filter(|(path, _)| !target.contains(path)) {
        let path = path.clone();
        if found.is_recoverable {
            plan.remove.push(path);
        } else if found.is_tracked {
            plan.refuse.push((path, DELETE));
        } else {
            plan.leave.push(path);
        }
    }
    plan
}

/// The folders above the removed files and below one of `roots`, deepest first.
pub fn emptied(removed: &[String], roots: &[String]) -> Vec<String> {
    let is_below = |folder: &str| roots.iter().any(|root| folder.strip_prefix(root.as_str()).is_some_and(|below| below.starts_with('/')));
    let mut folders = Vec::new();
    let mut seen = HashSet::new();
    for path in removed {
        let mut at = path.as_str();
        while let Some((folder, _)) = at.rsplit_once('/').filter(|(folder, _)| is_below(folder)) {
            if seen.insert(folder) {
                folders.push(folder.to_string());
            }
            at = folder;
        }
    }
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.len()));
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(tracked: &str, matching: &str, recoverable: &str, paths: &str) -> BTreeMap<String, Found> {
        let one = |path: char| Found { is_tracked: tracked.contains(path), is_target: matching.contains(path), is_recoverable: recoverable.contains(path) };
        paths.chars().map(|path| (path.to_string(), one(path))).collect()
    }

    #[test]
    fn only_what_history_holds_is_overwritten_or_removed() {
        let target = ["a", "b", "c", "e"].map(String::from);
        let plan = plan(target.iter(), &found("bcy", "b", "ex", "bcexyz"));
        assert_eq!((plan.write, plan.remove, plan.leave), (vec!["a".to_string(), "e".into()], vec!["x".to_string()], vec!["z".to_string()]));
        assert_eq!(plan.refuse, [("c".to_string(), OVERWRITE), ("y".to_string(), DELETE)]);
    }

    #[test]
    fn emptied_folders_come_deepest_first_and_never_a_named_one() {
        let removed = ["crates/a/sub/deep/x.rs", "crates/a/y.rs", "crates/ab/z.rs"].map(String::from);
        assert_eq!(emptied(&removed, &["crates/a".to_string()]), ["crates/a/sub/deep", "crates/a/sub"]);
    }
}
