use std::fs;

use kit_base::Env;

use super::*;

// 2026-10-15T12:00:00Z
const NOON: i64 = 1_792_065_600_000;
const MINUTE: i64 = 60_000;
const ANCHOR: &str = "# SESSION\n\n## Current state\n\nold state line\n\n## FRAMEWORK PROGRAMME\n\n- [2026-10-01] kept entry\n";

fn store(name: &str) -> (String, Env) {
    let dir = std::env::temp_dir().join(format!("kit-tsession-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".ai")).unwrap();
    let root = dir.to_string_lossy().into_owned();
    let registry = join(&[&root, "registry.json"]);
    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", registry.as_str())]);
    (root, env)
}

fn anchor(root: &str) -> String {
    join(&[root, ".ai", "SESSION.md"])
}

fn read(root: &str) -> String {
    fs::read_to_string(anchor(root)).unwrap()
}

fn options(now_ms: i64) -> WriteOptions {
    WriteOptions { append: false, replace: false, from_file: false, now_ms, backup: true }
}

#[test]
fn a_dated_line_goes_under_the_top_section_and_keeps_every_line() {
    let (root, env) = store("under");
    fs::write(anchor(&root), ANCHOR).unwrap();
    write_session(&root, "state now\nnext: ship", &options(NOON), &env).unwrap();
    assert!(read(&root).contains("## Current state\n\n- [2026-10-15 12:00] state now\n  next: ship\n\nold state line"));
    write_session(&root, "second", &options(NOON + MINUTE), &env).unwrap();
    assert!(read(&root).contains("- [2026-10-15 12:01] second\n- [2026-10-15 12:00] state now"));
    assert!(read(&root).contains("kept entry"));
}

#[test]
fn an_added_entry_renews_the_updated_line_and_says_how_many_old_ones_moved() {
    let (root, env) = store("renew");
    let old: String = (0..20).map(|n| format!("- [2026-10-01 00:00] entry {n} {}\n", "x".repeat(1_000))).collect();
    fs::write(anchor(&root), format!("# SESSION\n\nUpdated: 2026-08-04 (shipped) | Branch: master |\n\n## CURRENT STATE\n\n{old}")).unwrap();
    let done = write_session(&root, "state now", &options(NOON), &env).unwrap();
    assert!(read(&root).contains("\nUpdated: 2026-10-15 12:00 | Branch: master |\n"), "{}", read(&root));
    assert_eq!(done.moved, 12);
    let archived = fs::read_to_string(join(&[&root, ".ai", "SESSION-ARCHIVE.md"])).unwrap();
    assert_eq!(archived.matches("] entry ").count() + read(&root).matches("] entry ").count(), 20);
}

#[test]
fn a_missing_anchor_is_titled_and_one_without_headings_gets_the_line_on_top() {
    let (root, env) = store("missing");
    write_session(&root, "first", &options(NOON), &env).unwrap();
    assert_eq!(read(&root), "# SESSION\n\n- [2026-10-15 12:00] first\n");
    fs::write(anchor(&root), "loose notes\n").unwrap();
    write_session(&root, "top", &options(NOON), &env).unwrap();
    assert_eq!(read(&root), "- [2026-10-15 12:00] top\n\nloose notes\n");
}

#[test]
fn replace_needs_a_file_append_adds_a_block_and_backups_stay_at_twenty() {
    let (root, env) = store("replace");
    fs::write(anchor(&root), ANCHOR).unwrap();
    let refused = write_session(&root, "x", &WriteOptions { replace: true, ..options(NOON) }, &env);
    assert!(refused.unwrap_err().contains("needs a complete draft"));
    assert_eq!(read(&root), ANCHOR);
    assert!(write_session(&root, "  ", &options(NOON), &env).unwrap_err().contains("non-empty"));
    write_session(&root, "tail block", &WriteOptions { append: true, ..options(NOON) }, &env).unwrap();
    assert_eq!(read(&root), format!("{ANCHOR}\ntail block\n"));
    for i in 0..25 {
        write_session(&root, &format!("n{i}"), &options(NOON + i * MINUTE), &env).unwrap();
    }
    let folder = join(&[&root, ".ai", ".session-backups"]);
    let mut kept: Vec<String> = fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|f| f.ends_with(".md")).collect();
    kept.sort();
    assert_eq!(kept.len(), 20);
    assert!(fs::read_to_string(join(&[&folder, kept.last().unwrap()])).unwrap().contains("n23"));
    assert_eq!(fs::read_to_string(join(&[&folder, ".gitignore"])).unwrap(), "*\n");
}

#[test]
fn fix_needs_one_occurrence_and_drop_takes_the_continuation_lines() {
    let (root, env) = store("edit");
    fs::write(anchor(&root), "a x\nb x\n- gone\n  more\n- kept\n").unwrap();
    let two = edit_session(&root, &Edit::Fix { old: "x", new: "y" }, false, NOON, &env);
    assert!(two.unwrap_err().contains("\"x\" occurs 2 times"));
    assert_eq!(edit_session(&root, &Edit::Fix { old: "x", new: "y" }, true, NOON, &env).unwrap().changed, 2);
    assert_eq!(edit_session(&root, &Edit::Drop("gone"), false, NOON, &env).unwrap().changed, 1);
    assert_eq!(read(&root), "a y\nb y\n- kept\n");
    assert!(edit_session(&root, &Edit::Drop("absent"), false, NOON, &env).is_err());
}
