//! KIT-T2286: an `install` echoed into a shell is judged as the copy tool; a printed package install still passes. The
//! command strings are data and are never run.

use kit_base::Env;
use kit_shell::hits::scan_types::{Hit, ScanOptions, ScanPolicy};
use kit_shell::hits::shell_write_scan::scan_all_shell_writes;
use kit_shell::inert::kit_led::KitCall;
use kit_store::turn_state::TurnStore;
use serde_json::json;

struct RustSources;

impl ScanPolicy for RustSources {
    fn hit(&self, path: &str) -> Option<Hit> {
        path.contains(".rs").then(|| json!({ "path": path }))
    }

    fn code_hit(&self, _code: &str) -> Vec<Hit> {
        Vec::new()
    }
}

fn refused(command: &str) -> bool {
    let env = Env::from_process();
    let repo = env!("CARGO_MANIFEST_DIR");
    let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
    let call = KitCall { cwd: repo, kit_root: repo, env: &env, turns: &turns };
    !scan_all_shell_writes(command, &ScanOptions::new(&RustSources, &call, "bash")).is_empty()
}

#[test]
fn an_install_echoed_into_a_shell_is_refused() {
    for command in [
        r#"echo "install a.sh src/b.rs" | sh"#,
        "echo 'install a.sh src/b.rs' | sh",
        r#"echo \"install a.sh src/b.rs\" | sh"#,
        r#"echo "/usr/bin/install a.sh src/b.rs" | sh"#,
        "echo install a.sh src/b.rs | sh",
        r#"printf "install a.sh src/b.rs" | bash"#,
        r#"echo "cp a.sh src/b.rs" | sh"#,
    ] {
        assert!(refused(command), "passed: {command}");
    }
}

#[test]
fn a_printed_package_install_passes() {
    for command in [
        r#"echo "npm install left-pad src/b.rs" | sh"#,
        r#"echo "pip install requests src/b.rs" | sh"#,
        r#"echo "cargo install ripgrep src/b.rs" | sh"#,
        r#"echo "apt install jq src/b.rs" | sh"#,
        "npm install src/b.rs",
        "pip install -q src/b.rs",
        "cargo install --locked src/b.rs",
        "apt install src/b.rs",
    ] {
        assert!(!refused(command), "refused: {command}");
    }
}
