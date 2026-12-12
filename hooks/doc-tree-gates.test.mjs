// Tests for the doc-tree hook gates (KIT-T284): pre-write blocks a new crate/concern folder with
// no header doc, commit-gate blocks structural source changes that leave the doc tree behind,
// orient prints the trunk map. Throwaway git repos, real hook runs. Run: node hooks/doc-tree-gates.test.mjs

import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { ENV, ROOT, adopted, cleanup, git, hook, identify, reporter, script, TMP_REG } from './test-harness.mjs';
import { buildIndex, INDEX_REL } from '../scripts/doc-tree.mjs';
import { publicSurface } from './lib/doc-tree-gates.mjs';
import { recordProject } from './lib/registry.mjs';

const trustScripts = (path) => spawnSync(process.execPath, [join(ROOT, 'scripts', 'registry-set.mjs'), 'trust-scripts', path], { encoding: 'utf8', env: ENV });

const { ok, done } = reporter('doc-tree-gates');
const CITE = 'git commit -m "implements KIT-T284"';

function put(root, rel, text = '') {
  mkdirSync(dirname(join(root, rel)), { recursive: true });
  writeFileSync(join(root, rel), text);
}

// Adopted repo with one documented crate and a fresh index.
function treeRepo({ withIndex = true } = {}) {
  const d = identify(adopted(false));
  put(d, 'package.json', '{}');
  put(d, 'README.md', '# Trunk\n\nThe trunk map.\n');
  put(d, 'crates/alpha/Cargo.toml', '');
  put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n');
  put(d, 'crates/alpha/src/lib.rs', 'pub fn a() {}\n');
  if (withIndex) put(d, INDEX_REL, buildIndex(d));
  git(['add', '-A'], d);
  git(['commit', '-q', '-m', 'base [no-log: fixture]'], d);
  return d;
}
const write = (cwd, rel, content = 'x\n') => hook('pre-write.mjs', { tool_input: { file_path: join(cwd, rel), content } }, cwd);
const commit = (cwd) => hook('commit-gate.mjs', { tool_input: { command: CITE } }, cwd);

try {
  // --- (a) pre-write -------------------------------------------------------------
  {
    const d = treeRepo();
    ok('pre-write: new crate manifest with no README blocks', write(d, 'crates/beta/Cargo.toml', '[package]\n').code === 2);
    ok('pre-write: new concern folder source with no README blocks',
      write(d, 'crates/alpha/src/audio/mod.rs', 'pub fn b() {}\n').code === 2);
    put(d, 'crates/beta/README.md', '# beta\n\nBeta crate.\n');
    ok('pre-write: the same crate passes once its header doc exists', write(d, 'crates/beta/Cargo.toml', '[package]\n').code === 0);
    ok('pre-write: writing the header doc itself passes', write(d, 'crates/gamma/README.md', '# gamma\n\nGamma.\n').code === 0);
    ok('pre-write: a new file in an existing documented unit passes', write(d, 'crates/alpha/src/more.rs', 'pub fn c() {}\n').code === 0);
    put(d, 'crates/alpha/src/audio/old.rs', 'pub fn o() {}\n');
    ok('pre-write: new file in an existing folder lacking a header is a gap, not a new folder',
      write(d, 'crates/alpha/src/audio/new.rs', 'pub fn n() {}\n').code === 0);
    const blocked = write(d, 'crates/delta/Cargo.toml', '[package]\n');
    ok('pre-write: block names the check-id for exclusion', /doc-tree/.test(blocked.out));
    put(d, '.claude-kit-ignore.yaml', 'doc-tree:\n  - "crates/delta/**"\n');
    ok('pre-write: path exclusion lets it through', write(d, 'crates/delta/Cargo.toml', '[package]\n').code === 0);

    const plain = adopted(false);
    ok('pre-write: a repo without docs/TREE.md is untouched', write(plain, 'crates/beta/Cargo.toml', '[package]\n').code === 0);
  }

  // --- (b) commit-gate -----------------------------------------------------------
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/extra.rs', 'pub fn e() {}\n');
    git(['add', '-A'], d);
    const bare = commit(d);
    ok('commit: added source with no doc-tree change blocks', bare.code === 2 && /extra\.rs/.test(bare.out) && /doc-tree/.test(bare.out));

    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate, now with extras.\n');
    git(['add', '-A'], d);
    const stale = commit(d);
    ok('commit: header changed but index stale blocks', stale.code === 2 && /stale/.test(stale.out));

    put(d, INDEX_REL, buildIndex(d));
    git(['add', '-A'], d);
    ok('commit: header + regenerated index passes', commit(d).code === 0);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/lib.rs', 'pub fn a() { let _ = 1; }\n');
    git(['add', '-A'], d);
    ok('commit: modifying existing source needs no doc change', commit(d).code === 0);
  }
  {
    const d = treeRepo();
    git(['mv', 'crates/alpha/src/lib.rs', 'crates/alpha/src/core.rs'], d);
    ok('commit: renaming source without doc update blocks', commit(d).code === 2);
  }
  {
    const d = treeRepo();
    git(['rm', '-q', 'crates/alpha/src/lib.rs'], d);
    ok('commit: deleting source without doc update blocks', commit(d).code === 2);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/extra.rs', 'pub fn e() {}\n');
    put(d, '.claude-kit-ignore.yaml', 'doc-tree:\n  - "crates/alpha/src/extra.rs"\n');
    git(['add', '-A'], d);
    ok('commit: path exclusion lets structural change through', commit(d).code === 0);
  }
  {
    const d = treeRepo({ withIndex: false });
    put(d, 'crates/alpha/src/extra.rs', 'pub fn e() {}\n');
    git(['add', '-A'], d);
    ok('commit: repo without docs/TREE.md is untouched', commit(d).code === 0);
  }

  // --- (d) orphaned docs: lint and commit-gate ---------------------------------
  {
    const d = treeRepo();
    ok('lint: a fresh tree is clean', script('doc-tree.mjs', ['lint', d], d).code === 0);
    put(d, 'crates/alpha/docs/notes.md', '# Notes\n\nDetails.\n');
    const lint = script('doc-tree.mjs', ['lint', d], d);
    ok('lint: a doc no parent links to is an orphan-doc finding', lint.code === 1 && /orphan-doc\s+crates\/alpha\/docs\/notes\.md/.test(lint.out));
    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n\n[notes]: docs/notes.md\n');
    ok('lint: a reference-style link from the header doc reaches it', script('doc-tree.mjs', ['lint', d], d).code === 0);
    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n\nSee [docs](docs/) and [x](docs/notes.md "title").\n');
    put(d, 'crates/alpha/docs/README.md', '# Alpha docs\n\nThe docs folder.\n');
    ok('lint: a folder link and a titled link both count', script('doc-tree.mjs', ['lint', d], d).code === 0);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/docs/notes.md', '# Notes\n\nDetails.\n');
    git(['add', '-A'], d);
    const orphan = commit(d);
    ok('commit: adding a doc no parent links to blocks', orphan.code === 2 && /orphan/.test(orphan.out) && /notes\.md/.test(orphan.out) && /doc-tree/.test(orphan.out));

    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n\nSee [notes](docs/notes.md).\n');
    git(['add', '-A'], d);
    ok('commit: the same doc linked from its header passes', commit(d).code === 0);
    git(['commit', '-q', '-m', 'linked [no-log: fixture]'], d);

    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n');
    git(['add', '-A'], d);
    const unlinked = commit(d);
    ok('commit: removing the only link to a child blocks', unlinked.code === 2 && /no longer links/.test(unlinked.out) && /notes\.md/.test(unlinked.out));
    put(d, '.claude-kit-ignore.yaml', 'doc-tree:\n  - "crates/alpha/docs/**"\n');
    git(['add', '-A'], d);
    ok('commit: path exclusion lets an orphan through', commit(d).code === 0);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/docs/old.md', '# Old\n\nOld.\n');
    git(['add', '-A'], d);
    git(['commit', '-q', '-m', 'orphan backlog [no-log: fixture]'], d);
    put(d, 'README.md', '# Trunk\n\nThe trunk map, edited.\n');
    put(d, INDEX_REL, buildIndex(d));
    git(['add', '-A'], d);
    ok('commit: an orphan the commit does not touch is left to lint', commit(d).code === 0);
  }
  {
    const d = treeRepo({ withIndex: false });
    put(d, 'crates/alpha/docs/notes.md', '# Notes\n\nDetails.\n');
    git(['add', '-A'], d);
    ok('commit: a repo without docs/TREE.md may add an unlinked doc', commit(d).code === 0);
  }

  // --- (e) content reflection: a changed crate surface moves its docs ------------
  {
    ok('surface: a signature change differs', publicSurface('pub fn a() {}\n') !== publicSurface('pub fn a(x: u32) {}\n'));
    ok('surface: a body change does not differ', publicSurface('pub fn a() {}\n') === publicSurface('pub fn a() { let _ = 1; }\n'));
    ok('surface: crate-private items and test modules do not count',
      publicSurface('pub fn a() {}\n') === publicSurface('pub fn a() {}\npub(crate) fn b() {}\n#[cfg(test)]\nmod t { pub fn c() {} }\n'));
    ok('surface: a pub field and a pub use count',
      publicSurface('pub struct S { pub x: u32 }\n') !== publicSurface('pub struct S { pub x: u64 }\n')
      && publicSurface('pub use a::{b};\n') !== publicSurface('pub use a::{b, c};\n'));
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/lib.rs', 'pub fn a(x: u32) {}\n');
    git(['add', '-A'], d);
    const bare = commit(d);
    ok('commit: a changed public signature with no header doc change blocks',
      bare.code === 2 && /public surface/.test(bare.out) && /crates\/alpha\/README\.md/.test(bare.out) && /doc-tree/.test(bare.out));

    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n\nTakes an `x`.\n');
    git(['add', '-A'], d);
    ok('commit: the same change with the crate header touched passes', commit(d).code === 0);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/lib.rs', 'pub fn a() {}\npub(crate) fn hidden() {}\n');
    git(['add', '-A'], d);
    ok('commit: a crate-private addition needs no doc change', commit(d).code === 0);
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/lib.rs', 'mod inner;\npub fn a() {}\n');
    put(d, 'crates/alpha/src/inner.rs', 'pub fn deep() {}\n');
    put(d, 'crates/alpha/README.md', '# alpha\n\nAlpha crate.\n\nHas inner.\n');
    git(['add', '-A'], d);
    git(['commit', '-q', '-m', 'private module [no-log: fixture]'], d);
    put(d, 'crates/alpha/src/inner.rs', 'pub fn deep(x: u8) {}\n');
    git(['add', '-A'], d);
    ok('commit: a pub fn inside a private module is no public surface', commit(d).code === 0);
    put(d, 'crates/alpha/src/lib.rs', 'pub mod inner;\npub fn a() {}\n');
    put(d, 'crates/alpha/src/inner.rs', 'pub fn deep(x: u16) {}\n');
    git(['add', '-A'], d);
    const pub = commit(d);
    ok('commit: the module made pub puts its surface under the gate', pub.code === 2 && /public surface/.test(pub.out));
  }
  {
    const d = treeRepo();
    put(d, 'crates/alpha/src/lib.rs', 'pub fn a(x: u32) {}\n');
    put(d, '.claude-kit-ignore.yaml', 'doc-tree:\n  - "crates/alpha/src/lib.rs"\n');
    git(['add', '-A'], d);
    ok('commit: path exclusion lets a surface change through', commit(d).code === 0);
  }
  {
    const d = treeRepo({ withIndex: false });
    put(d, 'crates/alpha/src/lib.rs', 'pub fn a(x: u32) {}\n');
    git(['add', '-A'], d);
    ok('commit: a repo without docs/TREE.md may change a surface', commit(d).code === 0);
  }
  for (const [exit, code, trusted, label] of [
    [1, 2, true, 'a stale crates-md --check blocks in a trusted root'],
    [0, 0, true, 'a passing crates-md --check lets it through'],
    [1, 0, false, 'an opened but untrusted repo never has its own script run'],
  ]) {
    const d = treeRepo({ withIndex: false });
    put(d, 'scripts/crates-md.mjs', `console.log('docs/CRATES.md is stale'); process.exit(${exit});\n`);
    put(d, 'docs/CRATES.md', '# Crates\n');
    git(['add', '-A'], d);
    git(['commit', '-q', '-m', 'ledger [no-log: fixture]'], d);
    writeFileSync(TMP_REG, JSON.stringify({ projects: { fixture: d } }));
    if (trusted) ok('registry-set trust-scripts lists the root', trustScripts(d).status === 0);
    put(d, 'crates/alpha/Cargo.toml', '[package]\nname = "alpha"\n');
    git(['add', '-A'], d);
    const r = commit(d);
    ok(`commit: with a shipped crates-md, a manifest change where ${label}`, r.code === code && (code === 0 || /crates-md/.test(r.out)));
  }
  {
    writeFileSync(TMP_REG, '{}');
    const d = treeRepo();
    const bad = trustScripts(join(d, 'missing'));
    ok('registry-set trust-scripts refuses a path that is no git repo root', bad.status === 1 && !JSON.parse(readFileSync(TMP_REG, 'utf8')).trustedScripts);
    trustScripts(d);
    process.env.CLAUDE_KIT_REGISTRY = TMP_REG;
    recordProject('opened', d, null);
    const reg = JSON.parse(readFileSync(TMP_REG, 'utf8'));
    ok('recording an opened project keeps the trusted list and never extends it',
      reg.trustedScripts.length === 1 && reg.projects.opened === d);
  }
  writeFileSync(TMP_REG, '{}');

  // --- (c) orient ----------------------------------------------------------------
  {
    const d = treeRepo();
    const r = hook('orient.mjs', { hook_event_name: 'SessionStart' }, d);
    ok('orient: prints the trunk map when the doc tree is adopted',
      /--- DOC TREE/.test(r.out) && r.out.includes('crates/alpha — Alpha crate.'));
    const plain = hook('orient.mjs', { hook_event_name: 'SessionStart' }, treeRepo({ withIndex: false }));
    ok('orient: no DOC TREE section without docs/TREE.md', !/--- DOC TREE/.test(plain.out));
  }
} finally {
  cleanup();
}
done();
