//! An inline script fed to an interpreter by a heredoc is compared like any other writer (KIT-T2455).

use hook_hand_write_detect::CHECK;
use tree_changes::testing::Repo;

const NEW: &str = "pub fn b() {}\n";

/// The shape of the call that patched three untracked modules of a framework unnoticed.
const HEREDOC: &str = "cd rust/osc/src/formant && python - <<'E'\nimport re\ndef sub(f,pairs):\n    s=open(f,encoding='utf-8').read()\n    for a,b in pairs:\n        assert s.count(a)==1,(f,s.count(a),a)\n        s=s.replace(a,b)\n    open(f,'w',encoding='utf-8',newline='\\n').write(s)\nsub('source.rs',[\n('a', 'b'),\n])\nE\ncd /d/repo/rust && cargo check -p osc 2>&1 | grep -E \"^(error|warning)|-->|Finished\" -A6 | head -60; cd .. && git status --short | head -60; git log --oneline -4";

#[test]
fn a_heredoc_script_that_patches_tracked_files_from_the_repo_root_is_named() {
    let repo = Repo::new();
    let command = "cd . && python -I - <<'E'\nimport io\nB='src/'\ndef ed(p,rs):\n    t=open(B+p,encoding='utf8',newline='').read()\n    for a,b in rs:\n        t=t.replace(a,b)\n    open(B+p,'w',encoding='utf8',newline='').write(t)\ned('a.mjs',[('1','9')])\nE";
    let told = repo.call(CHECK, command, || repo.write("src/a.mjs", "export const a = 9;\n")).0.refusal.unwrap_or_default();
    assert!(told.contains("check-id source-shell-write") && told.contains("src/a.mjs"), "{told}");
}

#[test]
fn a_heredoc_script_that_patches_untracked_modules_is_named() {
    let repo = Repo::new();
    repo.write("rust/osc/src/formant/source.rs", "pub fn a() {}\n");
    repo.record_edit("rust/osc/src/formant/source.rs");
    std::thread::sleep(std::time::Duration::from_millis(60));
    let told = repo.call(CHECK, HEREDOC, || repo.write("rust/osc/src/formant/source.rs", NEW)).0.refusal.unwrap_or_default();
    assert!(told.contains("check-id source-shell-write") && told.contains("source.rs"), "{told}");
}
