//! A temp folder starts empty even where an earlier process of the same id left it behind (KIT-T2568). The one test of
//! its file, so no other takes a folder number between its two.

use std::path::Path;

use hook_core::testing::TempDir;

#[test]
fn a_folder_left_by_an_earlier_run_is_not_taken_over() {
    let first = TempDir::new("old");
    let number: u32 = first.path("").trim_end_matches(['/', '\\']).rsplit('-').next().and_then(|text| text.parse().ok()).expect("a numbered folder");
    let left = std::env::temp_dir().join(format!("kit-old-{}-{}", std::process::id(), number + 1));
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("left.json"), "{}").unwrap();
    let second = TempDir::new("old");
    let inherited = Path::new(&second.path("left.json")).exists();
    let _ = std::fs::remove_dir_all(&left);
    assert!(!inherited, "{} holds another run's files", second.path(""));
}
