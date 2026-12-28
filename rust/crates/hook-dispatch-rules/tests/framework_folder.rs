//! A framework's submodule folder may hold decisions and no `config.yml`, while its store, where they are written, is
//! the registered one under the data root. The checks read that store.

use std::fs;
use std::path::PathBuf;

use hook_dispatch_rules::brief_grounding::decision_store_roots;
use kit_base::Env;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let root = std::env::temp_dir().join(format!("kit-framework-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Folder(root)
    }

    fn path(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().replace('\\', "/")
    }

    fn write(&self, rel: &str, text: &str) {
        let file = self.0.join(rel);
        fs::create_dir_all(file.parent().expect("a folder")).expect("made");
        fs::write(file, text).expect("written");
    }

    /// A work tree whose git directory names `origin`.
    fn checkout(&self, tree: &str, git_dir: &str) {
        if git_dir != format!("{tree}/.git") {
            let above = "../".repeat(tree.split('/').count() - 1);
            self.write(&format!("{tree}/.git"), &format!("gitdir: {above}.git/modules/fw\n"));
        }
        self.write(&format!("{git_dir}/HEAD"), "ref: refs/heads/main\n");
        self.write(&format!("{git_dir}/objects/info/packs"), "");
        self.write(&format!("{git_dir}/refs/heads/.keep"), "");
        self.write(&format!("{git_dir}/config"), "[remote \"origin\"]\n\turl = git@example.com:o/fw.git\n");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_framework_folder_with_no_project_key_gives_way_to_the_store_its_decisions_are_written_in() {
    let folder = Folder::new();
    folder.checkout("game", "game/.git");
    folder.checkout("game/fw", "game/.git/modules/fw");
    folder.write("game/.gitmodules", "[submodule \"fw\"]\n\tpath = fw\n");
    folder.write("game/fw/.ai/decisions/RG-D001-old.md", "---\nid: RG-D001\n---\n");
    folder.checkout("checkout", "checkout/.git");
    folder.write("data/projects/fw/config.yml", "ids:\n  key: \"FW\"\n");
    folder.write("data/projects/fw/decisions/FW-D002-new.md", "---\nid: FW-D002\n---\n");
    folder.write("kit/frameworks/fw.md", "---\nname: fw\ndetect:\n  submodule: fw\n---\n\nContract.\n");
    let registry = format!("{{\"dataRoot\":\"{}\",\"projects\":{{\"fw\":\"{}\"}}}}", folder.path("data"), folder.path("checkout"));
    folder.write("registry.json", &registry);
    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", folder.path("registry.json").as_str())]);
    let decisions = |root: &str| {
        let stores = decision_store_roots(root, &env, &folder.path("kit"));
        stores.iter().map(|(source, root)| (source.clone(), fs::read_dir(format!("{root}/.ai/decisions")).map_or_else(|_| String::new(), |all| all.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()))).collect::<Vec<_>>()
    };
    let held = |source: &str, file: &str| (source.to_string(), file.to_string());

    assert_eq!(decisions(&folder.path("game")), [held("project", ""), held("fw", "FW-D002-new.md")], "from the game");
    assert_eq!(decisions(&folder.path("game/fw")), [held("project", "FW-D002-new.md")], "from inside the framework folder");

    folder.write("game/fw/.ai/config.yml", "ids:\n  key: \"FW\"\n");
    assert_eq!(decisions(&folder.path("game"))[1], held("fw", "RG-D001-old.md"), "a folder with a key is the store itself");
}
