//! For tests only: a database of one fixture store, built with the JavaScript hydrate.

use kit_base::Env;

use super::DB_ENV;

/// The environment a test asks with after `root`'s store was read into a database of its own in the temp folder, outside
/// the fixture's work tree. The fixture's config names an id key, or the store gets one here.
pub fn hydrated(root: &str) -> Env {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("kit-db-{}-{next}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the temp folder is writable");
    let config = std::path::Path::new(root).join(".ai").join("config.yml");
    if !config.exists() {
        let _ = std::fs::create_dir_all(config.parent().expect("the store folder"));
        std::fs::write(&config, "ids:\n  key: \"KIT\"\n").expect("fixture config");
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let db = folder.join("kit-test.sqlite").to_string_lossy().into_owned();
    let ran = std::process::Command::new("node").arg(script).args(["--root", root, "--db", &db]).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let mut env = Env::from_process();
    env.set(DB_ENV, &db);
    env
}
