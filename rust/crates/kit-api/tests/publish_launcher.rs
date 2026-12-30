//! `npm run publish:runtime` and its three siblings start the checkout's scripts, and with `CLAUDE_KIT_PUBLISH=rust` the
//! published program, through the shell npm takes by itself and through `sh`. All in a checkout and a runtime of the test's own.

use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };
/// The line each npm script has in the package.json of the kit. `cmd` takes a quote at the start of a line away, so the line
/// starts with a step that does nothing.
const SCRIPTS: [(&str, &str); 4] = [
    ("publish:runtime", r#"cd . && \"scripts/publish-runtime\""#),
    ("publish:back", r#"cd . && \"scripts/publish-runtime\" --back"#),
    ("publish:followup", r#"cd . && \"scripts/publish-runtime\" --followup"#),
    ("service:restart", r#"cd . && \"scripts/publish-runtime\" --restart-service"#),
];

struct Checkout(PathBuf);

impl Checkout {
    fn new() -> Checkout {
        let root = std::env::temp_dir().join(format!("kit publish launch {}", std::process::id()));
        let scripts = root.join("check out/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        for launcher in ["publish-runtime", "publish-runtime.cmd"] {
            std::fs::copy(Path::new(KIT).join("scripts").join(launcher), scripts.join(launcher)).unwrap();
        }
        // The scripts of this checkout only say that they ran, and end with a code of their own.
        for (script, code) in [("runtime-publish.mjs", 3), ("publish-service.mjs", 4)] {
            let says = format!("console.log('{script} ' + process.argv.slice(2).join('|'));\nprocess.exitCode = {code};\n");
            std::fs::write(scripts.join(script), says).unwrap();
        }
        let lines: Vec<String> = SCRIPTS.iter().map(|(name, line)| format!("\"{name}\": \"{line}\"")).collect();
        std::fs::write(root.join("check out/package.json"), format!("{{ \"scripts\": {{ {} }} }}", lines.join(", "))).unwrap();
        Checkout(root)
    }

    fn publish_program(&self) {
        let current = self.0.join("run time/current");
        std::fs::create_dir_all(current.join("bin")).unwrap();
        std::fs::create_dir_all(current.join("rust/crates/kit-publish")).unwrap();
        std::fs::copy(PROGRAM, current.join("bin").join(Path::new(PROGRAM).file_name().unwrap())).unwrap();
    }

    /// The exit code and what was printed.
    fn npm(&self, shell: Option<&str>, by_program: bool, args: &[&str]) -> (Option<i32>, String) {
        let mut command = Command::new(NPM);
        command.args(["run", "--silent"]).args(shell.map(|shell| format!("--script-shell={shell}"))).args(args);
        command.current_dir(self.0.join("check out")).env("CLAUDE_KIT_RUNTIME", self.0.join("run time")).env("CLAUDE_KIT_REGISTRY", self.0.join("none.json"));
        command.env("CLAUDE_KIT_HOOK_SERVICE_DIR", self.0.join("service")).env("HOME", &self.0).env("USERPROFILE", &self.0);
        command.env("GIT_CEILING_DIRECTORIES", &self.0).env_remove("CLAUDE_HOME").env_remove("CLAUDE_KIT_PUBLISH");
        if by_program {
            command.env("CLAUDE_KIT_PUBLISH", "rust");
        }
        let ran = command.output().unwrap();
        let said = [ran.stdout, ran.stderr].concat();
        (ran.status.code(), String::from_utf8_lossy(&said).trim().to_string())
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sh() -> Option<&'static str> {
    Command::new("sh").args(["-c", "exit 0"]).status().is_ok_and(|status| status.success()).then_some("sh")
}

#[test]
fn the_npm_scripts_reach_the_checkouts_scripts_and_the_program_when_told_to() {
    let package = std::fs::read_to_string(Path::new(KIT).join("package.json")).unwrap();
    for (name, line) in SCRIPTS {
        assert!(package.contains(&format!("\"{name}\": \"{line}\"")), "{name} of the kit is another line");
    }
    let checkout = Checkout::new();
    let shells: Vec<Option<&str>> = std::iter::once(None).chain(sh().map(Some)).collect();
    for shell in &shells {
        let ran = |args: &[&str]| checkout.npm(*shell, false, args);
        assert_eq!(ran(&["publish:runtime", "--", "--keep", "two words"]), (Some(3), "runtime-publish.mjs --keep|two words".to_string()), "{shell:?}");
        assert_eq!(ran(&["publish:back"]), (Some(3), "runtime-publish.mjs --back".to_string()), "{shell:?}");
        assert_eq!(ran(&["publish:followup", "--", "abc"]), (Some(3), "runtime-publish.mjs --followup|abc".to_string()), "{shell:?}");
        assert!(matches!(ran(&["service:restart"]), (Some(4), said) if said.starts_with("publish-service.mjs")), "{shell:?}");
        let (code, said) = checkout.npm(*shell, true, &["publish:runtime"]);
        assert!(code == Some(1) && said.ends_with("holds no publisher in Rust; nothing was done"), "{shell:?}: {code:?} {said}");
    }
    checkout.publish_program();
    for shell in &shells {
        for (script, says) in [
            ("publish:runtime", "runtime-publish: git rev-parse failed in "),
            ("publish:back", "runtime-publish: no earlier published copy to go back to (none recorded); `current` is unchanged"),
            ("publish:followup", "runtime-publish: no publish follow-up is recorded"),
            ("service:restart", "holds no hook service; a running one goes on"),
        ] {
            let (code, said) = checkout.npm(*shell, true, &[script]);
            assert!(code == Some(1) && said.contains(says), "{shell:?} {script}: {code:?} {said}");
        }
        assert!(checkout.npm(*shell, false, &["publish:back"]).1.starts_with("runtime-publish.mjs"), "only when told to");
    }
}
