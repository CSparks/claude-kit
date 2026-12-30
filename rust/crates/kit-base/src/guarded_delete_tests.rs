use std::path::PathBuf;

use super::*;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("kit-guarded-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("root")).unwrap();
        fs::create_dir_all(dir.join("far/unit")).unwrap();
        fs::write(dir.join("far/unit/kept.txt"), "x").unwrap();
        Place(dir)
    }

    fn root(&self) -> PathBuf {
        self.0.join("root")
    }

    fn far_side_survives(&self) -> bool {
        self.0.join("far/unit/kept.txt").exists()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A junction on Windows, which needs no right that a symbolic link does.
fn link(at: &Path, to: &Path) {
    #[cfg(windows)]
    {
        let native = |path: &Path| path.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &native(at), &native(to)]).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn a_plain_folder_beneath_the_root_goes_with_what_it_holds() {
    let place = Place::new("plain");
    let unit = place.root().join("debug/unit");
    fs::create_dir_all(unit.join("deep")).unwrap();
    link(&unit.join("deep/link"), &place.0.join("far"));
    remove_folder_beneath(&place.root(), &unit).unwrap();
    assert!(!unit.exists() && place.root().join("debug").exists());
    assert!(place.far_side_survives(), "a link inside the folder is not followed");
}

#[test]
fn a_link_on_the_way_or_at_the_end_refuses_the_delete() {
    let place = Place::new("link");
    link(&place.root().join("way"), &place.0.join("far"));
    for folder in ["way", "way/unit"] {
        assert!(remove_folder_beneath(&place.root(), &place.root().join(folder)).is_err(), "{folder}");
    }
    assert!(place.far_side_survives() && !is_plain_folder(&place.root().join("way")));
}

#[test]
fn the_root_itself_and_what_is_outside_it_stay() {
    let place = Place::new("outside");
    let root = place.root();
    for folder in [root.clone(), place.0.join("far"), root.join("../far"), root.join("none")] {
        assert!(remove_folder_beneath(&root, &folder).is_err(), "{}", folder.display());
    }
    assert!(root.exists() && place.far_side_survives());
}
