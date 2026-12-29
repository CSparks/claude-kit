//! A fixture starts empty even where an earlier process of the same id left its folder behind (KIT-T2568). The one test
//! of its file, so no other takes a fixture number between its two.

use std::path::Path;

use hook_parity::Side;

#[test]
fn a_folder_left_by_an_earlier_run_is_not_taken_over() {
    let number = |side: &Side| side.dir.rsplit('-').next().and_then(|text| text.parse::<u32>().ok()).expect("a numbered folder");
    let first = Side::new("old");
    let left = std::env::temp_dir().join(format!("kit-parity-old-{}-{}", std::process::id(), number(&first) + 1));
    std::fs::create_dir_all(left.join("state")).unwrap();
    std::fs::write(left.join("state/left.json"), "{}").unwrap();
    let second = Side::new("old");
    let inherited = Path::new(&second.dir).join("state/left.json").exists();
    let _ = std::fs::remove_dir_all(&left);
    assert!(!inherited, "{} holds another run's state", second.dir);
}
