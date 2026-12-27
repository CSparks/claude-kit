//! An agent definition is read once an event however many roster rows ask about its type.

use kit_base::Env;
use kit_store::tickets::model_tag::Definitions;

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
