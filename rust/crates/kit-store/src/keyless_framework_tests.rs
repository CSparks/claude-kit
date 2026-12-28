//! A framework's submodule folder with no project key gives way to its keyed, registered store in every reader of a
//! framework store.

use std::fs;
use std::path::PathBuf;

use kit_base::Env;

use crate::cache::testing::hydrated;
use crate::dispatch::framework_scope::is_framework_store;
use crate::dispatch::inbox_rulings::{pending_notes, unpromoted_rulings};
use crate::questions::q_framework::framework_stores;
use crate::registry::{read_registry, registry_path};

const NAME: &str = "rapid-game";

struct Folder(PathBuf);

impl Folder {
    /// A game whose framework submodule has an `.ai` and no config, and the framework's own registered checkout.
    fn new(label: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("kit-keyless-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = Folder(root);
        folder.checkout("game/.git");
        folder.write("game/rapid-game/.git", "gitdir: ../.git/modules/fw\n");
        folder.checkout("game/.git/modules/fw");
        folder.checkout("checkout/.git");
        folder.write("game/.gitmodules", "[submodule \"rapid-game\"]\n\tpath = rapid-game\n");
        folder.write("game/rapid-game/.ai/decisions/RG-D001-old.md", "---\nid: RG-D001\n---\n");
        folder.write("checkout/.ai/config.yml", "ids:\n  key: \"RG\"\n");
        folder.write("checkout/.ai/inbox/2026-01-01-0000-a.md", "a ruling: one checkout");
        folder.write("kit/frameworks/rapid-game.md", "---\nname: rapid-game\ndetect:\n  submodule: rapid-game\n---\n\nContract.\n");
        folder.write("registry.json", &format!("{{\"projects\":{{\"{NAME}\":\"{}\"}}}}", folder.path("checkout")));
        folder
    }

    fn path(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().replace('\\', "/")
    }

    fn write(&self, rel: &str, text: &str) {
        let file = self.0.join(rel);
        fs::create_dir_all(file.parent().expect("a folder")).expect("made");
        fs::write(file, text).expect("written");
    }

    fn checkout(&self, git_dir: &str) {
        self.write(&format!("{git_dir}/HEAD"), "ref: refs/heads/main\n");
        self.write(&format!("{git_dir}/config"), "[remote \"origin\"]\n\turl = git@example.com:o/fw.git\n");
    }

    fn env(&self) -> Env {
        Env::from_pairs([("CLAUDE_KIT_REGISTRY", self.path("registry.json").as_str())])
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_request_gates_framework_stores_hold_the_keyed_store() {
    let folder = Folder::new("stores");
    let env = folder.env();
    let stores = framework_stores(&folder.path("game"), &folder.path("kit/frameworks"), &env);
    let found: Vec<(String, String)> = stores.iter().map(|s| (s.scope.clone(), s.ai_dir.replace('\\', "/"))).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "RG");
    assert!(found[0].1.ends_with("/checkout/.ai"), "{found:?}");
}

#[test]
fn the_keyless_framework_folder_counts_as_the_framework_store() {
    let folder = Folder::new("scope");
    let env = folder.env();
    let registry = read_registry(&registry_path(&env));
    assert!(is_framework_store(&folder.path("game/rapid-game"), &registry, &env));
    assert!(!is_framework_store(&folder.path("game"), &registry, &env), "the game is not the framework");
}

#[test]
fn rulings_resting_in_the_keyed_inbox_are_found_from_the_keyless_folder() {
    let folder = Folder::new("inbox");
    let mut env = hydrated(&folder.path("checkout"));
    env.set("CLAUDE_KIT_REGISTRY", &folder.path("registry.json"));
    let inside = folder.path("game/rapid-game");
    assert_eq!(pending_notes(&env, &inside).expect("the database answers"), ["2026-01-01-0000-a.md"]);
    let titles: Vec<String> = unpromoted_rulings(&env, &inside, 0, "Chris").expect("the database answers").into_iter().map(|r| r.title).collect();
    assert_eq!(titles, ["a ruling: one checkout"]);
}
