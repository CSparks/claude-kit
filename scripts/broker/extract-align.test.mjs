// extract-align.test.mjs — a bisect by `git archive` extracts into one shared target folder (KIT-T2139): archive members keep
// commit-time mtimes older than the artifacts of the commit built before, so cargo reused another commit's build. A workspace
// that is no git checkout is aligned by content, like a dirty file of a checkout (content-align.mjs).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { alignSources } from './content-align.mjs';
import { g } from './patchkit.mjs';
import { cleanup, makeRepo, tempDir } from './testkit.mjs';

const OLD_S = 1_700_000_000;
const mtimeS = (path) => statSync(path).mtimeMs / 1000;

function extract(dir, lib) {
  mkdirSync(join(dir, 'src'), { recursive: true });
  writeFileSync(join(dir, 'Cargo.toml'), '[package]\nname = "x"\nversion = "0.1.0"\n');
  writeFileSync(join(dir, 'src', 'lib.rs'), lib);
  writeFileSync(join(dir, 'src', 'other.rs'), 'pub fn other() {}\n');
  writeFileSync(join(dir, 'logo.png'), 'not source');
  for (const file of ['Cargo.toml', 'src/lib.rs', 'src/other.rs', 'logo.png']) utimesSync(join(dir, file), OLD_S, OLD_S);
}

test('an extract of another commit touches exactly the sources whose content differs from the last build', () => {
  const target = tempDir('extract-target-');
  const first = tempDir('extract-a-');
  const second = tempDir('extract-b-');
  try {
    extract(first, 'pub fn f() -> u32 { 0 }\n');
    extract(second, 'pub fn f() -> u32 { 464 }\n');
    assert.equal(alignSources(first, target).touched, 0, 'the first build in a folder has no earlier record');
    assert.equal(mtimeS(join(first, 'src', 'lib.rs')), OLD_S);
    assert.equal(alignSources(second, target).touched, 1, 'only lib.rs differs from the commit built before');
    assert.ok(mtimeS(join(second, 'src', 'lib.rs')) > OLD_S, 'the changed source is fresher than the earlier artifacts');
    assert.equal(mtimeS(join(second, 'src', 'other.rs')), OLD_S, 'an identical source keeps its mtime and its artifact');
    assert.equal(mtimeS(join(second, 'logo.png')), OLD_S, 'a file cargo does not fingerprint is never touched');
    assert.equal(alignSources(first, target).touched, 1, 'going back is a difference too');
    assert.ok(mtimeS(join(first, 'src', 'lib.rs')) > OLD_S);
  } finally { cleanup(target); cleanup(first); cleanup(second); }
});

test('a workspace root is found above the folder the build starts in', () => {
  const target = tempDir('extract-target-');
  const one = tempDir('extract-a-');
  const two = tempDir('extract-b-');
  try {
    for (const [dir, lib] of [[one, 'pub fn f() {}\n'], [two, 'pub fn f() { 1; }\n']]) {
      extract(dir, lib);
      writeFileSync(join(dir, 'Cargo.toml'), '[workspace]\nmembers = ["crates/x"]\n');
      mkdirSync(join(dir, 'crates', 'x', 'src'), { recursive: true });
      writeFileSync(join(dir, 'crates', 'x', 'Cargo.toml'), '[package]\nname = "x"\nversion = "0.1.0"\n');
      writeFileSync(join(dir, 'crates', 'x', 'src', 'lib.rs'), lib);
      utimesSync(join(dir, 'crates', 'x', 'src', 'lib.rs'), OLD_S, OLD_S);
    }
    alignSources(join(one, 'crates', 'x'), target);
    assert.equal(alignSources(join(two, 'crates', 'x'), target).touched, 2, 'the root src/lib.rs and the member lib.rs differ; the manifests do not');
  } finally { cleanup(target); cleanup(one); cleanup(two); }
});

test('an extract built after a git checkout treats every source as changed, and the other way round', () => {
  const target = tempDir('extract-target-');
  const repo = makeRepo(tempDir('extract-repo-'));
  const copy = tempDir('extract-c-');
  try {
    writeFileSync(join(repo, 'README'), 'readme\n');
    g(['add', '-A'], repo);
    g(['commit', '-qm', 'readme'], repo);
    alignSources(repo, target);
    extract(copy, 'pub fn f() {}\n');
    const afterGit = alignSources(copy, target).touched;
    assert.equal(afterGit, 3, 'Cargo.toml, lib.rs and other.rs: the checkout built last, so nothing is known about the extract');
    utimesSync(join(repo, 'README'), OLD_S, OLD_S);
    assert.ok(alignSources(repo, target).touched >= 1, 'the checkout built after an extract touches its tracked files');
    assert.ok(mtimeS(join(repo, 'README')) > OLD_S);
    utimesSync(join(repo, 'README'), OLD_S, OLD_S);
    assert.equal(alignSources(repo, target).touched, 0, 'two checkout builds in a row compare as before');
    assert.equal(mtimeS(join(repo, 'README')), OLD_S);
  } finally { cleanup(target); cleanup(repo); cleanup(copy); }
});

test('an extract inside an ignored folder of a checkout is judged as an extract, not as the host repo', () => {
  const target = tempDir('extract-target-');
  const repo = makeRepo(tempDir('extract-host-'));
  try {
    const inside = join(repo, 'target', 'bisect', 'abc');
    const other = join(repo, 'target', 'bisect', 'def');
    extract(inside, 'pub fn f() -> u32 { 0 }\n');
    extract(other, 'pub fn f() -> u32 { 1 }\n');
    alignSources(inside, target);
    assert.equal(alignSources(other, target).touched, 1, 'lib.rs differs from the extract built before, whatever the host repo holds');
    assert.ok(mtimeS(join(other, 'src', 'lib.rs')) > OLD_S);
  } finally { cleanup(target); cleanup(repo); }
});
