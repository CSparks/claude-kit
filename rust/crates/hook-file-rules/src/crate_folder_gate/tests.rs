use super::*;
use hook_core::testing::TempDir;

const PACKAGE: &str = "[package]\nname = \"a\"\n";

fn workspace() -> TempDir {
    let temp = TempDir::new("crate-folder");
    temp.write("Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\n  \"world/*\", # glob\n  \"tools/fixed\",\n  \"engine/**\",\n]\nexclude = [\"world/skipped\"]\n");
    temp.write("world/existing/Cargo.toml", PACKAGE);
    temp
}

fn judge(temp: &TempDir, below: &str) -> Option<Violation> {
    let cwd = temp.path("");
    let file = temp.path(below);
    crate_folder_violation(&file, Path::new(&file).exists(), &cwd)
}

#[test]
fn a_first_file_other_than_the_manifest_is_refused() {
    let temp = workspace();
    for (below, rel) in [
        ("world/fresh/src/geom.rs", "world/fresh"),
        ("world/fresh/src/lib.rs", "world/fresh"),
        ("world/fresh/README.md", "world/fresh"),
        ("tools/fixed/src/main.rs", "tools/fixed"),
    ] {
        assert_eq!(judge(&temp, below).map(|v| v.rel), Some(rel.to_string()), "{below}");
    }
    assert!(judge(&temp, "engine/deep/src/lib.rs").is_some());
}

#[test]
fn the_manifest_and_folders_that_are_no_member_pass() {
    let temp = workspace();
    for below in [
        "world/fresh/Cargo.toml",
        "world/existing/src/more.rs",
        "world/skipped/src/lib.rs",
        "docs/notes.md",
        "world/loose.rs",
        "build-notes.md",
    ] {
        assert_eq!(judge(&temp, below), None, "{below}");
    }
}

#[test]
fn what_cannot_be_read_judges_nothing() {
    let temp = workspace();
    temp.write("odd/Cargo.toml", "[workspace]\nmembers = [\"crates/[ab]\"]\n");
    temp.write("broken/Cargo.toml", "[workspace\nmembers = ");
    temp.write("single/Cargo.toml", PACKAGE);
    temp.write("nomembers/Cargo.toml", "[workspace]\nresolver = \"2\"\n");
    for below in ["odd/crates/a/src/lib.rs", "broken/x/lib.rs", "single/newdir/x.rs", "nomembers/world/a/x.rs"] {
        assert_eq!(judge(&temp, below), None, "{below}");
    }
}

#[test]
fn only_the_manifest_write_counts_as_a_batch_in_progress() {
    let temp = workspace();
    let dir = temp.path("world/fresh");
    let at = |below: &str| join(Style::native(), &[&dir, below]);
    assert_eq!(crate_batch(&at("Cargo.toml"), &dir), CrateBatch::InProgress);
    assert_eq!(crate_batch(&slashed(&at("Cargo.toml")), &dir), CrateBatch::InProgress);
    for below in ["src/geom.rs", "README.md", "src/Cargo.toml", "build.rs"] {
        assert_eq!(crate_batch(&at(below), &dir), CrateBatch::LeftBroken, "{below}");
    }
}
