//! The folders the sweep leaves alone: the trees the kit stays out of and the ones on the maintainer's hold list.
//!
//! A folder is judged by every path it is known by, the written one and the real one, against both of the spared folder's: a
//! link leads round neither.

use kit_base::jspath::{self, Style};

use crate::guard::within;
use crate::holds::Hold;

type Ways = Vec<String>;

pub struct Spared {
    excluded: Vec<Ways>,
    held: Vec<(Hold, Ways)>,
}

/// The paths of `path`: as written, in full, and the real one, that of the nearest folder above it where it is not there.
fn ways(cwd: &str, path: &str) -> Ways {
    let full = jspath::resolve(Style::native(), cwd, &[path]);
    let real = jspath::nearest_real(&full);
    vec![full, real]
}

fn covers(spared: &Ways, paths: &[String]) -> bool {
    paths.iter().any(|path| spared.iter().any(|root| within(path, root)))
}

fn lies_in(spared: &Ways, paths: &[String]) -> bool {
    paths.iter().any(|path| spared.iter().any(|root| within(root, path)))
}

impl Spared {
    /// A relative path starts at `cwd`.
    pub fn new(excluded: &[String], held: Vec<Hold>, cwd: &str) -> Spared {
        Spared {
            excluded: excluded.iter().map(|root| ways(cwd, root)).collect(),
            held: held.into_iter().map(|hold| (hold.clone(), ways(cwd, &hold.dir))).collect(),
        }
    }

    /// Whether a folder known by `paths` is or lies in an excluded tree.
    pub fn excludes(&self, paths: &[String]) -> bool {
        self.excluded.iter().any(|root| covers(root, paths))
    }

    /// The same for a full path with its real one looked up.
    pub fn excludes_path(&self, path: &str) -> bool {
        self.excludes(&ways("", path))
    }

    /// Whether anything known by `paths` is excluded or holds something that is: what cargo's files in it are deleted by name.
    pub fn excludes_any_of(&self, paths: &[String]) -> bool {
        self.excludes(paths) || self.excluded.iter().any(|root| lies_in(root, paths))
    }

    /// The hold on a folder known by `paths` or on one above it.
    pub fn hold_on(&self, paths: &[String]) -> Option<Hold> {
        self.held.iter().find(|(_, held)| covers(held, paths)).map(|(hold, _)| hold.clone())
    }

    /// The same, or a hold on something in it.
    pub fn hold_in(&self, paths: &[String]) -> Option<Hold> {
        self.hold_on(paths).or_else(|| self.held.iter().find(|(_, held)| lies_in(held, paths)).map(|(hold, _)| hold.clone()))
    }

    /// Whether deleting a folder known by `paths` as a whole would take a spared one with it.
    pub fn is_in(&self, paths: &[String]) -> bool {
        self.excludes_any_of(paths) || self.hold_in(paths).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_judged_by_every_path_it_has_and_by_what_lies_in_it() {
        let root = if cfg!(windows) { "C:\\no-such" } else { "/no-such" };
        let at = |below: &str| vec![jspath::resolve(Style::native(), root, &[below])];
        let hold = Hold { dir: "app/target/debug".to_string(), reason: "mine".to_string(), ..Hold::default() };
        let spared = Spared::new(&["fleet".to_string()], vec![hold.clone()], root);
        assert!(spared.excludes(&at("fleet")) && spared.excludes(&at("fleet/app/target")) && !spared.excludes(&at("fleet-two")));
        assert!(spared.excludes(&[at("app"), at("fleet/app")].concat()), "one of its paths is enough");
        assert!(!spared.excludes(&at(".")) && spared.excludes_any_of(&at(".")));
        assert_eq!((spared.hold_on(&at("app/target/debug/deps")), spared.hold_on(&at("app/target"))), (Some(hold.clone()), None));
        assert_eq!(spared.hold_in(&at("app/target")), Some(hold));
        assert!(spared.is_in(&at("app/target")) && !spared.is_in(&at("app/target/release")));
    }
}
