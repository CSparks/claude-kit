//! Which of a tree's untracked files a build compares with the last one. A tree may hold tens of thousands of them, so build
//! output folders are left out and the rest is capped, the files a compile reads first.

/// Untracked files compared at most.
pub const MOST_UNTRACKED: usize = 5_000;
/// Folders a build or a package manager fills.
const OUTPUT_FOLDERS: [&str; 2] = ["target", "node_modules"];
/// Below a source folder, one of those names is a module like any other.
const SOURCE_FOLDER: &str = "src";

/// Whether `path`, relative to its repository with `/`, lies in build output. `target_dir` is the build's own, relative
/// the same way, where it lies inside the repository.
pub fn is_build_output(path: &str, target_dir: Option<&str>) -> bool {
    if target_dir.is_some_and(|dir| !dir.is_empty() && path.strip_prefix(dir).is_some_and(|below| below.starts_with('/'))) {
        return true;
    }
    let folders: Vec<&str> = path.split('/').rev().skip(1).collect();
    !folders.contains(&SOURCE_FOLDER) && folders.iter().any(|folder| OUTPUT_FOLDERS.contains(folder))
}

fn is_compiled(path: &str) -> bool {
    path.ends_with(".rs") || path.ends_with("Cargo.toml")
}

/// The untracked files to compare, and how many were left out as build output and as past the cap.
pub fn chosen(mut untracked: Vec<String>, target_dir: Option<&str>) -> (Vec<String>, usize, usize) {
    let listed = untracked.len();
    untracked.retain(|path| !is_build_output(path, target_dir));
    let output = listed - untracked.len();
    untracked.sort_by_key(|path| !is_compiled(path));
    let over = untracked.len().saturating_sub(MOST_UNTRACKED);
    untracked.truncate(MOST_UNTRACKED);
    (untracked, output, over)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_output_is_left_out_and_a_module_of_that_name_is_not() {
        for output in ["target/debug/a.rs", "crates/a/target/x", "web/node_modules/p/i.js", "out/custom/debug/x"] {
            assert!(is_build_output(output, Some("out/custom")), "{output}");
        }
        for source in ["src/target/mod.rs", "crates/a/src/target/b.rs", "target", "docs/target.md", "out/customs/x"] {
            assert!(!is_build_output(source, Some("out/custom")), "{source}");
        }
    }

    #[test]
    fn past_the_cap_the_compiled_files_stay() {
        let mut listed: Vec<String> = (0..MOST_UNTRACKED + 10).map(|i| format!("captures/{i}.png")).collect();
        listed.push("crates/a/src/new.rs".to_string());
        listed.push("target/debug/built".to_string());
        let (kept, output, over) = chosen(listed, None);
        assert_eq!((kept.len(), output, over), (MOST_UNTRACKED, 1, 11));
        assert_eq!(kept[0], "crates/a/src/new.rs");
    }
}
