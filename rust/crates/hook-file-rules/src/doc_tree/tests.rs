use super::*;
use hook_core::testing::TempDir;

fn repo() -> TempDir {
    let temp = TempDir::new("doc-tree");
    temp.write("Cargo.toml", "[workspace]\n");
    temp.write("README.md", "# Trunk\nThe map.\n");
    temp.write("crates/a/Cargo.toml", "[package]\n");
    temp.write("crates/a/README.md", "# A\n\nDoes **a** [thing](x.md).\n");
    temp.write("crates/a/src/lib.rs", "");
    temp.write("crates/a/src/parts/p.rs", "");
    temp.write("crates/a/tests/t.rs", "");
    temp.write("crates/a/x.md", "# X\n");
    temp.write("lost.md", "# Lost\n");
    temp
}

#[test]
fn units_index_and_orphans_follow_the_tree() {
    let temp = repo();
    let root = temp.path("");
    let tree = Tree::walk(&root);
    let units: Vec<(String, UnitKind)> = find_units(&tree).into_iter().map(|u| (u.dir, u.kind)).collect();
    assert_eq!(
        units,
        [(String::new(), UnitKind::Root), ("crates/a".into(), UnitKind::Crate), ("crates/a/src/parts".into(), UnitKind::Concern)]
    );
    let index = build_index(&root, &tree);
    assert!(index.contains("- [.](../README.md) — The map.\n  - [crates/a](../crates/a/README.md) — Does a thing.\n    - `crates/a/src/parts` — (no header doc)\n"), "{index}");
    assert_eq!(orphan_docs(&root, &tree), ["lost.md"]);
    assert_eq!(trunk_map(&root), [". — The map.", "  crates/a — Does a thing."]);
    assert!(!adopted_doc_tree(&root));
    temp.write(INDEX_REL, &index);
    assert!(adopted_doc_tree(&root));
}

#[test]
fn links_are_read_as_repo_paths() {
    let found = doc_link_targets("a/README.md", "[x](../b%20c/) [y](/top.md#s) [z](https://e.com)\n[r]: <sub/d.md>\n");
    assert_eq!(found, ["b c", "b c/README.md", "top.md", "top.md/README.md", "a/sub/d.md", "a/sub/d.md/README.md"]);
}
