//! A refresh that fails is told to whoever asks the database, and tried again with no further change. In a file of its own:
//! what is due is one state for the whole process.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kit_base::Env;
use kit_cache_watch::start;
use kit_store::cache::{items, Query};

const PATIENCE: Duration = Duration::from_secs(30);

/// The real hydrate, unless a file named `broken` lies in the fixture's home.
fn script(home: &Path) -> String {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    format!(
        "import {{ existsSync }} from 'node:fs';\nimport {{ spawnSync }} from 'node:child_process';\n\
         if (existsSync({broken:?})) {{ console.error('the disk is full'); process.exit(1); }}\n\
         process.exit(spawnSync(process.execPath, [{real:?}, ...process.argv.slice(2)], {{ stdio: 'inherit' }}).status);\n",
        broken = home.join("broken")
    )
}

#[test]
fn a_failed_refresh_is_said_and_tried_again() {
    let home = std::env::temp_dir().join(format!("kit-cache-failed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let write = |rel: &str, text: &str| {
        let file = home.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    write("kit/scripts/hydrate-db.mjs", &script(&home));
    write("zz/.ai/config.yml", "ids:\n  key: ZF\n");
    write("zz/.ai/tickets/ZF-T1-a.md", "---\nid: ZF-T1\nstatus: todo\n---\n");
    write("registry.json", &format!("{{\"projects\":{{\"zz\":{:?}}}}}", home.join("zz")));
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_REGISTRY", &home.join("registry.json").to_string_lossy());
    env.set("CLAUDE_KIT_DB", &home.join("cache/db.sqlite").to_string_lossy());
    let status = || items(&env, &Query { scope: "ZF", ..Query::default() }).map(|found| found.first().map(|item| item.status.clone()).unwrap_or_default());
    let until = |what: &str, wanted: &dyn Fn(&Result<String, String>) -> bool| {
        let started = Instant::now();
        loop {
            let now = status().map_err(|why| why.to_string());
            if wanted(&now) {
                return;
            }
            assert!(started.elapsed() < PATIENCE, "{what}: {now:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };

    let _watch = start(&env, &home.join("kit").to_string_lossy());
    until("the first comparison", &|now| *now == Ok("todo".to_string()));
    write("broken", "");
    write("zz/.ai/tickets/ZF-T1-a.md", "---\nid: ZF-T1\nstatus: review\n---\n");
    until("the failure is said", &|now| now.as_ref().is_err_and(|why| why.contains("its refresh failed: the disk is full")));
    fs::remove_file(home.join("broken")).unwrap();
    until("it is tried again", &|now| *now == Ok("review".to_string()));
}
