//! Is a path in `closed_paths`? The list of the checkout the call stands in applies, and the list of every folder above
//! the path that declares one. Where no list applies, every file is closed: nothing says what a clean room may read.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_base::local_path::leads_away;
use kit_store::config::closed_paths;
use kit_store::exclusions::glob_to_regexp;

type List = Rc<Vec<String>>;

pub struct Closed {
    /// The list of the call's own checkout.
    own: List,
    /// The list each folder declares, read once.
    folders: RefCell<HashMap<String, List>>,
    answers: RefCell<HashMap<String, bool>>,
}

/// The path with its existing part resolved (links, 8.3 names), forward-slashed, case-folded where the disk ignores case.
/// None where what the path names cannot be told: a link on the way leads to another machine or may not be read, or a
/// folder of it is written with a colon.
fn canonical(path: &str) -> Option<String> {
    let full = jspath::resolve(Style::native(), path, &[]);
    let full = file_of_stream(&full)?;
    if leads_away(full) {
        return None;
    }
    let text = jspath::slashed(&jspath::nearest_real(full));
    let text = text.trim_end_matches('/');
    Some(if cfg!(windows) { text.to_lowercase() } else { text.to_string() })
}

/// Windows reads `a.h::$DATA` as `a.h`: the path up to a colon after the drive. None where a separator follows the colon, as
/// in `vendor::$INDEX_ALLOCATION/a.h`, which opens `vendor/a.h`.
fn file_of_stream(full: &str) -> Option<&str> {
    let drive = "C:".len();
    let colon = if cfg!(windows) { full.get(drive..).and_then(|rest| rest.find(':')) } else { None };
    let Some(colon) = colon else { return Some(full) };
    let (file, stream) = full.split_at(drive + colon);
    (!stream.contains(['/', '\\'])).then_some(file)
}

/// `//host/share`, in any slashes: a folder of another machine, which may be this one under another name.
fn names_a_share(path: &str) -> bool {
    let slashed = jspath::slashed(path);
    slashed.strip_prefix("//").is_some_and(|rest| rest.split('/').filter(|part| !part.is_empty()).nth(1).is_some())
}

/// An entry closes the path it names and everything under it.
fn closes(entry: &str, path: &str) -> bool {
    let glob = entry.contains(['*', '?']).then(|| glob_to_regexp(entry.trim_start_matches('/'))).flatten();
    let mut at = path;
    while !at.is_empty() {
        // glob_to_regexp drops a pattern's leading slash, so the path is matched without its own.
        if glob.as_ref().map_or(at == entry, |glob| glob.is_match(at.trim_start_matches('/'))) {
            return true;
        }
        at = &at[..at.rfind('/').unwrap_or(0)];
    }
    false
}

/// The entries a folder's config declares, absolute.
fn list_of(root: &str) -> List {
    let entries = closed_paths(root);
    if entries.is_empty() {
        return List::default();
    }
    let base = canonical(root).unwrap_or_else(|| jspath::slashed(root));
    // An entry that cannot be told closes the whole folder.
    Rc::new(entries.iter().map(|entry| canonical(&jspath::resolve(Style::native(), &base, &[entry])).unwrap_or_else(|| base.clone())).collect())
}

impl Closed {
    pub fn new(call: &Call) -> Closed {
        let root = call.root();
        let own = if root.is_empty() { List::default() } else { list_of(&root) };
        Closed { own, folders: RefCell::default(), answers: RefCell::default() }
    }

    /// Whether the call's own checkout says what is closed.
    pub fn has_list(&self) -> bool {
        !self.own.is_empty()
    }

    fn judge(&self, path: &str) -> bool {
        let Some(full) = canonical(path) else { return true };
        let mut lists = vec![self.own.clone()];
        for folder in Path::new(path).ancestors().skip(1).filter_map(Path::to_str).filter(|f| !f.is_empty()) {
            let list = self.folders.borrow_mut().entry(folder.to_string()).or_insert_with(|| list_of(folder)).clone();
            lists.push(list);
        }
        if lists.iter().all(|list| list.is_empty()) {
            return local_files::is_file(path);
        }
        lists.iter().any(|list| list.iter().any(|entry| closes(entry, &full)))
    }

    pub fn holds(&self, path: &str) -> bool {
        // A share is refused unasked, and `//` before a comment names nothing.
        if path.starts_with("//") || path.starts_with(r"\\") {
            return names_a_share(path);
        }
        if let Some(&known) = self.answers.borrow().get(path) {
            return known;
        }
        let held = self.judge(path);
        self.answers.borrow_mut().insert(path.to_string(), held);
        held
    }
}
