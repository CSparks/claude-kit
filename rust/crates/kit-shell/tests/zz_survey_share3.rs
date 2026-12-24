//! Temporary probe: which collected commands the Rust scan refuses and the JavaScript passed. Not committed.

use kit_base::Env;
use kit_shell::hits::scan_types::{Ambiguous, Hit, Removals, ScanOptions, ScanPolicy, Sweep};
use kit_shell::hits::shell_write_scan::scan_all_shell_writes;
use kit_shell::inert::kit_led::KitCall;
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

struct Policy;

impl ScanPolicy for Policy {
    fn hit(&self, path: &str) -> Option<Hit> {
        const SOURCE: [&str; 18] = [
            "rs", "mjs", "js", "ts", "tsx", "jsx", "py", "go", "c", "cc", "cpp", "h", "hpp", "java", "kt", "cs", "rb",
            "sh",
        ];
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let source = SOURCE.iter().chain(&["ps1", "wgsl", "toml"]).any(|s| s.eq_ignore_ascii_case(ext));
        source.then(|| json!({ "path": path }))
    }
    fn code_hit(&self, _code: &str) -> Vec<Hit> {
        Vec::new()
    }
    fn read_script(&self, _path: &str) -> Option<String> {
        None
    }
    fn judges_ambiguity(&self) -> bool {
        true
    }
    fn ambiguous(&self, unread: &Ambiguous) -> Option<Hit> {
        Some(json!({ "path": "(ambiguous)", "reason": unread.reason }))
    }
}

impl Removals for Policy {
    fn unresolved(&self, operand: &str) -> Hit {
        json!({ "unresolved": operand })
    }
    fn sweep(&self, s: &Sweep) -> Hit {
        json!({ "sweep": s.verb })
    }
}

#[test]
fn survey() {
    let Ok(file) = std::env::var("KIT_SURVEY") else { return };
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&file).expect("cases")).expect("json");
    let env = Env::from_process();
    let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
    let mut out = Vec::new();
    for case in cases.iter().filter(|c| c["js"] == 0) {
        let (cmd, cwd) = (case["cmd"].as_str().unwrap_or(""), case["cwd"].as_str().unwrap_or(""));
        let call = KitCall { cwd, kit_root: "D:/dev/claude-kit", env: &env, turns: &turns };
        let mut options = ScanOptions::new(&Policy, &call, case["shell"].as_str().unwrap_or("bash"));
        options.removals = Some(&Policy);
        let hits = scan_all_shell_writes(cmd, &options);
        if !hits.is_empty() {
            out.push(json!({ "cmd": cmd, "hits": hits }));
        }
    }
    let lines: Vec<String> = out.iter().map(Value::to_string).collect();
    println!("newly refused: {}", lines.len());
    std::fs::write(format!("{file}.newly"), lines.join("\n")).expect("out");
}
