//! An agent definition is read once an event however many roster rows ask about its type.

use kit_base::Env;
use kit_store::tickets::model_tag::Definitions;

/// A session in a framework submodule finds the definitions of the project above it, whatever number of types it asks for.
#[test]
fn the_projects_above_a_submodule_are_found_without_a_program() {
    let base = std::env::temp_dir().join(format!("kit-definition-above-{}", std::process::id()));
    let (game, library) = (base.join("game"), base.join("library"));
    let write = |file: std::path::PathBuf, text: &str| {
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(file, text).expect("a file");
    };
    write(library.join("a.txt"), "a");
    write(game.join(".claude/agents/one.md"), "---\nname: one\njob: build\n---\n");
    write(game.join(".claude/agents/two.md"), "---\nname: two\njob: plan\n---\n");
    let git = |dir: &std::path::Path, args: &[&str]| {
        let own = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "protocol.file.allow=always"];
        let done = std::process::Command::new("git").current_dir(dir).args(own).args(args).output().expect("git");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    };
    for dir in [&library, &game] {
        git(dir, &["init", "-q"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", "x"]);
    }
    git(&game, &["submodule", "add", "-q", &library.to_string_lossy(), "fw"]);
    let event = Env::from_process().for_event();
    let jobs = |root: &std::path::Path| {
        let root = root.to_string_lossy().replace('\\', "/");
        ["one", "two", "none"].map(|name| Definitions { env: &event, kit_root: "" }.definition_job(&root, name))
    };
    assert_eq!(jobs(&game.join("fw")), ["build", "plan", ""]);
    assert_eq!(jobs(&library), ["", "", ""], "nothing is above it");
    assert_eq!(event.starts() + event.shared_starts(), 0);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn an_event_reads_a_definition_once_and_the_next_event_reads_it_again() {
    let root = std::env::temp_dir().join(format!("kit-definition-once-{}", std::process::id()));
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).expect("a folder");
    let file = agents.join("probe.md");
    let write = |job: &str| std::fs::write(&file, format!("---\nname: probe\njob: {job}\n---\n")).expect("a definition");
    let kit_root = root.to_string_lossy().into_owned();
    let service = Env::from_process();
    let job = |env: &Env| Definitions { env, kit_root: &kit_root }.definition_job("", "claude-kit:probe");

    write("build");
    let event = service.for_event();
    assert_eq!(job(&event), "build");
    write("plan");
    assert_eq!(job(&event), "build");
    assert_eq!(job(&service.for_event()), "plan");
    let _ = std::fs::remove_dir_all(&root);
}
