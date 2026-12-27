//! Is a path in `closed_paths`? The list of the checkout the call stands in applies, and the list of every folder above
//! the path that declares one. Where no list applies, every file is closed: nothing says what a clean room may read.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use hook_core::Call;
use kit_base::jspath::{self, Style};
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
fn canonical(path: &str) -> String {
    let mut at = std::path::PathBuf::from(path);
    let mut tail = Vec::new();
    let real = loop {
        if let Ok(real) = std::fs::canonicalize(&at) {
            break real;
        }
        let Some(name) = at.file_name().map(ToOwned::to_owned) else { break at };
        tail.push(name);
        if !at.pop() {
            break at;
        }
    };
    let full = tail.iter().rev().fold(real, |path, name| path.join(name));
    let text = full.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).trim_end_matches('/');
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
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
    let base = canonical(root);
    Rc::new(entries.iter().map(|entry| canonical(&jspath::resolve(Style::native(), &base, &[entry]))).collect())
}

impl Closed {
    pub fn new(call: &Call) -> Closed {
        let root = call.root();
        let own = if root.is_empty() { List::default() } else { list_of(&root) };
        Closed { own, folders: RefCell::default(), answers: RefCell::default() }
    }

    fn judge(&self, path: &str) -> bool {
        let full = canonical(path);
        let mut lists = vec![self.own.clone()];
        for folder in Path::new(path).ancestors().skip(1).filter_map(Path::to_str).filter(|f| !f.is_empty()) {
            let list = self.folders.borrow_mut().entry(folder.to_string()).or_insert_with(|| list_of(folder)).clone();
            lists.push(list);
        }
        if lists.iter().all(|list| list.is_empty()) {
            return Path::new(path).is_file();
        }
        lists.iter().any(|list| list.iter().any(|entry| closes(entry, &full)))
    }

    pub fn holds(&self, path: &str) -> bool {
        // A network path is never touched: asking another machine can outlast the check.
        if path.starts_with("//") || path.starts_with(r"\\") {
            return false;
        }
        if let Some(&known) = self.answers.borrow().get(path) {
            return known;
        }
        let held = self.judge(path);
        self.answers.borrow_mut().insert(path.to_string(), held);
        held
    }
}
