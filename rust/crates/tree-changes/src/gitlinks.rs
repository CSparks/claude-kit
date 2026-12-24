//! The submodule pointers a call could move: those of its repo and, when that is a submodule, its own in the repo above.
//! Read from files.

use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::paths::git_root;
use kit_base::repo_fs::head_commit;
use kit_base::Env;

/// A submodule at `rel` of the repo `root`, with the commit it stands at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gitlink {
    pub root: String,
    pub rel: String,
    pub head: String,
}

impl Gitlink {
    /// The commit it stands at now.
    fn now(&self) -> String {
        head_commit(&format!("{}/{}", self.root, self.rel))
    }

    pub(crate) fn moved(&self) -> bool {
        self.now() != self.head
    }
}

fn submodules(root: &str) -> Vec<String> {
    let text = fs::read_to_string(format!("{root}/.gitmodules")).unwrap_or_default();
    let path = |line: &str| Some(line.trim().strip_prefix("path")?.trim_start().strip_prefix('=')?.trim().to_string());
    text.lines().filter_map(path).collect()
}

pub(crate) fn gitlinks(root: &str, env: &Env) -> Vec<Gitlink> {
    let link = |root: &str, rel: String| {
        let mut link = Gitlink { root: root.to_string(), rel, head: String::new() };
        link.head = link.now();
        link
    };
    let mut links: Vec<Gitlink> = submodules(root).into_iter().map(|rel| link(root, rel)).collect();
    if fs::metadata(format!("{root}/.git")).is_ok_and(|meta| meta.is_file()) {
        let above = git_root(&jspath::dirname(Style::native(), root), env);
        let own = root.strip_prefix(&above).map(|rel| rel.trim_start_matches('/').to_string());
        links.extend(own.filter(|rel| !above.is_empty() && submodules(&above).contains(rel)).map(|rel| link(&above, rel)));
    }
    links
}
