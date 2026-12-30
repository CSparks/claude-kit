//! The `mod name;` lines of Rust sources, and the file each one names.

use kit_base::jspath::{basename, dirname, join, slashed, Style};
use kit_base::local_files::{exists, read_text};

/// The files whose modules stand beside them; those of any other file stand in a folder of its name.
const FOLDER_ROOTS: [&str; 3] = ["lib", "main", "mod"];

/// Each `mod name;` line of `text`, and whether a `cfg` stands in front of it.
pub fn mod_lines(text: &str) -> Vec<(&str, bool)> {
    let mut found = Vec::new();
    let mut guarded = false;
    for line in text.lines() {
        let mut rest = line.trim();
        while rest.starts_with("#[") {
            guarded |= rest.starts_with("#[cfg(");
            rest = rest.split_once(']').map_or("", |(_, after)| after.trim_start());
        }
        if rest.is_empty() || rest.starts_with("//") {
            continue;
        }
        if rest.starts_with("pub") {
            rest = rest.split_once(' ').map_or("", |(_, after)| after);
        }
        if let Some(name) = rest.strip_prefix("mod ").and_then(|named| named.split_once(';')).map(|(name, _)| name.trim()) {
            found.push((name, guarded));
        }
        guarded = false;
    }
    found
}

/// The files `mod name;` in `parent` may name, in the order the compiler looks.
pub fn files_of(parent: &str, name: &str) -> Option<[String; 2]> {
    let (folder, file) = parent.rsplit_once('/')?;
    let stem = file.trim_end_matches(".rs");
    let base = if FOLDER_ROOTS.contains(&stem) { folder.to_string() } else { format!("{folder}/{stem}") };
    Some([format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")])
}

/// The source that names the module `path` in a line with no `cfg` in front of it, and the module's name. `path` is a source
/// file or a module's folder, absolute.
pub fn linked_by(path: &str) -> Option<(String, String)> {
    let style = Style::native();
    let module = match basename(style, path) {
        "mod.rs" => dirname(style, path),
        file if file.ends_with(".rs") => path[..path.len() - ".rs".len()].to_string(),
        _ if exists(&join(style, &[path, "mod.rs"])) => path.to_string(),
        _ => return None,
    };
    let (folder, name) = (dirname(style, &module), basename(style, &module).to_string());
    let beside = FOLDER_ROOTS.iter().map(|root| join(style, &[&folder, &format!("{root}.rs")]));
    let named = |parent: &String| read_text(parent).is_ok_and(|text| mod_lines(&text).contains(&(name.as_str(), false)));
    let parent = beside.chain([format!("{folder}.rs")]).find(named)?;
    Some((slashed(&parent), name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn a_module_is_found_from_its_file_or_folder_and_only_through_a_line_every_build_reads() {
        let dir = TempDir::new("module-lines");
        dir.write("src/lib.rs", "mod a;\npub(crate) mod folder;\n#[cfg(wip_x)]\nmod later;\n// mod said;\n");
        dir.write("src/a.rs", "mod below;\n");
        for file in ["src/a/below.rs", "src/folder/mod.rs", "src/later.rs", "src/said.rs", "src/other.rs"] {
            dir.write(file, "");
        }
        let linked = |path: &str| linked_by(&dir.path(path)).map(|(parent, name)| format!("{} {name}", parent.rsplit('/').next().unwrap()));
        assert_eq!(linked("src/a.rs").as_deref(), Some("lib.rs a"));
        assert_eq!(linked("src/a/below.rs").as_deref(), Some("a.rs below"));
        for path in ["src/folder/mod.rs", "src/folder"] {
            assert_eq!(linked(path).as_deref(), Some("lib.rs folder"), "{path}");
        }
        for path in ["src/later.rs", "src/said.rs", "src/other.rs", "src/lib.rs", "src/a", "src"] {
            assert_eq!(linked(path), None, "{path}");
        }
    }
}
