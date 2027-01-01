//! Which paths of a Rust source lead into another crate: `kit_base::percent::decoded` names nothing of this crate, however
//! it is spelled at its end (KIT-T2625).

use std::collections::BTreeSet;

use kit_base::local_path::LocalPath;
use regex::{Captures, Regex};

use crate::removed_in_use::MANIFEST;

/// The crates every source sees without naming them in its manifest.
const ALWAYS: &[&str] = &["std", "core", "alloc"];
const DEPENDENCIES: &str = "dependencies";

/// The other crates the sources of one crate can name.
pub(crate) struct Foreign(BTreeSet<String>);

/// The names a manifest gives its dependencies, as a source spells them.
fn dependencies(manifest: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut in_section = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[').and_then(|line| line.split(']').next()) {
            in_section = section.ends_with(DEPENDENCIES);
            found.extend(section.rsplit_once('.').filter(|(before, _)| before.ends_with(DEPENDENCIES)).map(|(_, name)| name.to_string()));
        } else if in_section {
            found.extend(line.split(['=', '.', ' ']).next().filter(|name| !name.is_empty() && !name.starts_with('#')).map(str::to_string));
        }
    }
    found.into_iter().map(|name| name.trim_matches(['"', '\'']).replace('-', "_")).collect()
}

impl Foreign {
    /// For the crate in the folder `root`.
    pub(crate) fn of(root: &str) -> Foreign {
        let manifest = LocalPath::of(MANIFEST, root).and_then(|file| file.read_text().ok()).unwrap_or_default();
        let mut names = dependencies(&manifest);
        names.extend(ALWAYS.iter().map(|name| name.to_string()));
        Foreign(names)
    }

    /// Whether a path of `text` that begins with `first` leads into another crate: `first` is one, or a `use` takes it from
    /// one. A module of that name declared or imported there comes before it.
    pub(crate) fn leads_out(&self, text: &str, first: &str) -> bool {
        // The name itself is taken at the end of a path, or by a `self` in the group behind it.
        let named = format!(r"\b{first}\s*(?:[,;}}]|::\s*\{{[^{{}};]*\bself\b)");
        let own = format!(r"\bmod\s+{first}\b|\buse\s+(?:crate|self|super)\b[^;]*{named}");
        if Regex::new(&own).is_ok_and(|own| own.is_match(text)) {
            return false;
        }
        let taken = Regex::new(&format!(r"\buse\s+(?:::)?(\w+)::[^;]*{named}"));
        self.0.contains(first) || taken.is_ok_and(|taken| taken.captures_iter(text).any(|found| self.0.contains(&found[1])))
    }

    /// Whether a `use` of `text` takes `name` from another crate: every mention there is then that crate's.
    pub(crate) fn gives(&self, text: &str, name: &str) -> bool {
        let imported = Regex::new(&format!(r"(?m)^[ \t]*(?:pub(?:\([^)\n]*\))?[ \t]+)?use[ \t]+(?:::)?(\w+)::[^;]*\b{name}\b"));
        imported.is_ok_and(|imported| imported.captures_iter(text).any(|found| self.leads_out(text, &found[1])))
    }

    /// `text` with `name` written over at the end of every path that leads into another crate, each line where it was.
    pub(crate) fn written_over(&self, text: &str, name: &str) -> String {
        let Ok(path) = Regex::new(&format!(r"(?m)(^|[^:\w])((?:::)?(\w+)(?:::\w+)*::){name}\b")) else { return text.to_string() };
        path.replace_all(text, |found: &Captures| {
            if self.leads_out(text, &found[3]) { format!("{}{}{}", &found[1], &found[2], "_".repeat(name.len())) } else { found[0].to_string() }
        })
        .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_names_its_dependencies_in_every_form() {
        let manifest = "[package]\nname = \"game\"\n[dependencies]\n# a note\nkit-base.workspace = true\nrg = { path = \"x\" }\n\"far-one\"=\"1\"\n\n[target.'cfg(windows)'.dependencies]\nwindows-sys = \"0.61\"\n[dev-dependencies.probe]\nversion = \"1\"\n[features]\nfast = []\n";
        assert_eq!(dependencies(manifest).into_iter().collect::<Vec<_>>(), ["far_one", "kit_base", "probe", "rg", "windows_sys"]);
    }
}
