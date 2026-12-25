//! Whether a file is a test program a CMake build folder produced (hooks/lib/cmake-test-exe.mjs): the output of a
//! CMake target (its `<target>.dir` folder sits in the target's folder, or under that folder's CMakeFiles) that the
//! folder's CTestTestfile.cmake names. A hand copy, a file outside a build folder and a target CTest does not name are
//! not.

use std::path::Path;

use kit_base::jspath::{basename, dirname, join, resolve, Style};

const CACHE: &str = "CMakeCache.txt";
const CTEST_FILE: &str = "CTestTestfile.cmake";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestExe {
    pub exe: String,
    /// The build folder: the nearest parent that holds CMakeCache.txt.
    pub root: String,
}

fn exists(parts: &[&str]) -> bool {
    Path::new(&join(Style::native(), parts)).exists()
}

fn named_by_ctest(folder: &str, target: &str) -> bool {
    let Ok(bytes) = std::fs::read(join(Style::native(), &[folder, CTEST_FILE])) else { return false };
    let escaped = fancy_regex::escape(target);
    let named = format!(
        r"(?<![A-Za-z0-9_.-]){escaped}(?![A-Za-z0-9_.-])|(?<![A-Za-z0-9_.]){escaped}-[A-Za-z0-9_]+_(?:include|tests)\.cmake"
    );
    fancy_regex::Regex::new(&named).is_ok_and(|re| re.is_match(&String::from_utf8_lossy(&bytes)).unwrap_or(false))
}

pub fn cmake_test_exe(cwd: &str, file: &str) -> Option<TestExe> {
    let style = Style::native();
    let exe = resolve(style, cwd, &[file]);
    if !Path::new(&exe).exists() {
        return None;
    }
    let name = basename(style, &exe);
    let target = match name.rfind('.') {
        Some(at) if at > 0 && name != ".." => &name[..at],
        _ => name,
    };
    let mut folders = vec![dirname(style, &exe)];
    while let Some(dir) = folders.last().filter(|dir| !exists(&[dir, CACHE])) {
        let up = dirname(style, dir);
        if up == *dir {
            return None;
        }
        folders.push(up);
    }
    let root = folders.last()?.clone();
    let objects = format!("{target}.dir");
    let home = folders.iter().find(|dir| exists(&[dir, &objects]) || exists(&[dir, "CMakeFiles", &objects]))?;
    named_by_ctest(home, target).then(|| TestExe { exe: exe.clone(), root })
}
