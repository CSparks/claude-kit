//! A failure that went with its file. Cargo finds a test, an example and a benchmark by its file, so one that is deleted is
//! compiled no more, and no check comes that would pass over it. A deleted module of the library or of a test still fails.

use std::io::ErrorKind;

use kit_base::local_files::metadata;

use super::Marker;
use crate::pattern::{lazy, slashed};

/// Whether every error of the marker is in one such file, which is not there now.
pub(super) fn went_with_its_file(marker: &Marker) -> bool {
    let (file, crate_dir) = (slashed(&marker.file).to_lowercase(), slashed(&marker.crate_dir).to_lowercase());
    let is_target = file.strip_prefix(&format!("{crate_dir}/")).is_some_and(|rel| lazy!(r"^(?:tests|examples|benches)/(?:[^/]+\.rs|[^/]+/main\.rs)$").is_match(rel));
    let in_file = |error: &String| {
        let site = lazy!(r"(?:\(|^)([^()\s]+?):[0-9]+:[0-9]+(?:\)$|: )").captures(error).map(|found| slashed(&found[1]).to_lowercase());
        site.is_some_and(|site| file == site || file.ends_with(&format!("/{}", site.trim_start_matches("./"))))
    };
    is_target && std::iter::once(&marker.error).chain(&marker.others).all(in_file) && metadata(&marker.file).is_err_and(|why| why.kind() == ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn only_a_whole_target_that_is_deleted_and_held_every_error_is_gone() {
        let temp = TempDir::new("gone");
        let crate_dir = temp.path("tree/a");
        let marker = |rel: &str, others: &[&str]| Marker {
            file: format!("{crate_dir}/{rel}"),
            crate_dir: crate_dir.clone(),
            error: format!("error[E0425]: cannot find value `x` (a/{rel}:1:15)"),
            others: others.iter().map(|error| error.to_string()).collect(),
            ..Marker::default()
        };
        for rel in ["tests/tmp.rs", "examples/show/main.rs", "benches/b.rs"] {
            assert!(went_with_its_file(&marker(rel, &[&format!("error: no such field ({}:9:2)", format!("a/{rel}").replace('/', "\\"))])), "{rel}");
        }
        for rel in ["src/lib.rs", "src/ball.rs", "tests/support/mod.rs", "tests/support/deep/main.rs"] {
            assert!(!went_with_its_file(&marker(rel, &[])), "{rel}");
        }
        assert!(!went_with_its_file(&marker("tests/tmp.rs", &["error: mismatched types (a/src/lib.rs:3:1)"])), "another file fails too");
        assert!(!went_with_its_file(&marker("tests/tmp.rs", &["error: linking with `link.exe` failed"])), "an error that names no file");
        temp.write("tree/a/tests/tmp.rs", "x");
        assert!(!went_with_its_file(&marker("tests/tmp.rs", &[])), "it is still there");
    }
}
