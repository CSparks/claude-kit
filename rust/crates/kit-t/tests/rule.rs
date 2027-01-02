//! The command line of `t rule`: it adds a rule to the register of the kit the machine names, makes the files that carry it
//! new, and says why it refuses. Every run writes in a kit of its own.

use std::fs;
use std::path::{Path, PathBuf};

use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::command::{Answer, Call};

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const LINE: &str = "Zebras cross quietly under purple lanterns.";

struct Kit(PathBuf);

impl Drop for Kit {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Kit {
    fn new(name: &str) -> Kit {
        let kit = Kit(std::env::temp_dir().join(format!("kit-t-rule-{name}-{}", std::process::id())));
        kit.file("package.json", "{\"name\":\"claude-kit\"}");
        kit.file(".ai/config.yml", "ids:\n  key: TST\n  pad: 3\n");
        fs::create_dir_all(kit.0.join("agents")).unwrap();
        fs::create_dir_all(kit.0.join("machine/temp")).unwrap();
        kit.copy("docs/rules/register.tsv");
        kit.copy("docs/wait-rule.md");
        kit.copy("user-config/CLAUDE.global.md");
        kit.copy("docs/rules/main-session.txt");
        for topic in fs::read_dir(format!("{KIT}/docs/rules/topics")).unwrap().flatten() {
            kit.copy(&format!("docs/rules/topics/{}", topic.file_name().to_string_lossy()));
        }
        kit
    }

    fn file(&self, below: &str, text: &str) {
        let path = self.0.join(below);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn copy(&self, below: &str) {
        self.file(below, &fs::read_to_string(Path::new(KIT).join(below)).unwrap());
    }

    fn read(&self, below: &str) -> String {
        fs::read_to_string(self.0.join(below)).unwrap()
    }

    fn run(&self, line: &[&str]) -> Answer {
        let mut env = Env::from_process();
        for name in ["CLAUDE_PROJECT_DIR", "CLAUDE_KIT_UNBOUNDED_AI", "KIT_USER"] {
            env.remove(name);
        }
        env.set("CLAUDE_KIT_REPO", &self.0.to_string_lossy());
        for (name, below) in [
            ("CLAUDE_KIT_REGISTRY", "registry.json"),
            ("CLAUDE_KIT_TURN_STATE", "turns"),
            ("CLAUDE_KIT_CACHE_DIR", "cache"),
            ("CLAUDE_KIT_HOOK_SERVICE_DIR", "service"),
            ("TEMP", "temp"),
            ("TMP", "temp"),
            ("TMPDIR", "temp"),
        ] {
            env.set(name, &self.0.join("machine").join(below).to_string_lossy());
        }
        let args = std::iter::once("rule").chain(line.iter().copied()).map(str::to_string).collect();
        kit_t::run(&Call::new(args, self.0.to_string_lossy().into_owned(), env, KIT.to_string(), Clock::system().now_ms)).expect("this program answers it")
    }
}

#[test]
fn a_rule_is_added_looked_up_and_the_made_files_checked() {
    let kit = Kit::new("add");
    let added = kit.run(&[LINE, "--id", "zebra-crossing", "--topic", "git", "--source", "KIT-D255"]);
    assert!(added.code == 0 && added.stdout.contains("zebra-crossing -> tier 3, topic git"), "{added:?}");
    assert!(kit.read("docs/rules/register.tsv").contains(&format!("zebra-crossing\t3\tgit\tany\t-\tall\t-\tKIT-D255\t{LINE}\n")));
    let checked = kit.run(&["--check"]);
    assert!(checked.code == 0 && checked.stdout.contains("up to date"), "{checked:?}");
}

#[test]
fn a_made_file_edited_by_hand_is_named_and_made_new() {
    let kit = Kit::new("sync");
    kit.file("user-config/CLAUDE.global.md", "by hand\n");
    let stale = kit.run(&["--check"]);
    assert!(stale.code != 0 && stale.stderr.contains("user-config/CLAUDE.global.md"), "{stale:?}");
    let synced = kit.run(&["--sync"]);
    assert!(synced.code == 0 && kit.read("user-config/CLAUDE.global.md").starts_with("# Global engineering contract"), "{synced:?}");
}

#[test]
fn what_cannot_be_a_rule_is_refused_with_its_reason() {
    let kit = Kit::new("refused");
    let before = kit.read("docs/rules/register.tsv");
    for (line, why) in [
        (vec![LINE, "--id", "zebra"], "usage: t rule"),
        (vec![LINE, "--id", "zebra", "--topic", "zoo", "--source", "KIT-D255"], "no topic 'zoo'"),
        (vec![LINE, "--id", "zebra", "--topic", "git", "--source", "KIT-D255", "--act", "comit"], "--act:"),
        (vec![LINE, "--id", "zebra", "--topic", "git", "--source", "KIT-D255", "--tier", "2"], "--act goes with tier 2"),
        (vec!["Stay on main: make no clones, branches or worktrees.", "--id", "zebra", "--topic", "git", "--source", "KIT-D255"], "it repeats 'stay-on-main'"),
    ] {
        let refused = kit.run(&line);
        assert!(refused.code != 0 && refused.stderr.contains(why), "{why}: {refused:?}");
    }
    assert_eq!(kit.read("docs/rules/register.tsv"), before);
}
