// framework-drift-gitdir (KIT-T2052): the census runs git only in the git directory it checked, read the way git reads it.
// Table-driven: a `.git` pointer file or `commondir` file with any whitespace git does not strip, a second line, a missing prefix
// or a git directory without HEAD, objects or refs is unverified and never run; a plain CRLF-ended pointer is read.
// Temp repos only. Run: node hooks/framework-drift-gitdir.test.mjs

import { mkdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, git, identify, reporter, tmpDir } from '../test-harness.mjs';
import { gitPaths, readGitPointer } from './lib/framework-drift/git-dir-check.mjs';
import { safeGit, verifiedGitDir } from './lib/framework-drift/safe-git.mjs';
import { readDrift } from './lib/framework-drift/state.mjs';

const { ok, done } = reporter('framework-drift-gitdir');
const base = tmpDir('kit-drift-gitdir-');
const forward = (path) => path.replace(/\\/g, '/');

const POINTERS = [
  ['a plain pointer', 'gitdir: x', 'x'],
  ['a CRLF line end', 'gitdir: x\r\n', 'x'],
  ['an LF line end', 'gitdir: x\n', 'x'],
  ['no line end', 'gitdir: x', 'x'],
  ['a path with an inner space', 'gitdir: a b\n', 'a b'],
];
for (const [name, text, want] of POINTERS) ok(`readGitPointer reads ${name}`, readGitPointer(text, 'gitdir: ') === want);
const REFUSED = [
  ['leading whitespace before the prefix', ' gitdir: x\n'],
  ['a tab before the prefix', '\tgitdir: x\n'],
  ['no space after the colon', 'gitdir:x\n'],
  ['two spaces after the colon', 'gitdir:  x\n'],
  ['a tab after the prefix', 'gitdir: \tx\n'],
  ['trailing spaces', 'gitdir: x  \n'],
  ['a trailing tab', 'gitdir: x\t\n'],
  ['a second line', 'gitdir: x\ngitdir: y\n'],
  ['a second line after a CR', 'gitdir: x\rgitdir: y\n'],
  ['a different prefix', 'gitdirs: x\n'],
  ['an empty path', 'gitdir: \n'],
  ['a byte order mark', '﻿gitdir: x\n'],
];
for (const [name, text] of REFUSED) ok(`readGitPointer refuses ${name}`, readGitPointer(text, 'gitdir: ') === null);
ok('readGitPointer reads a commondir (no prefix) and refuses whitespace and a second line there too',
  readGitPointer('../..\n') === '../..' && readGitPointer('../.. \n') === null && readGitPointer('../..\nx\n') === null && readGitPointer(' ../..') === null);

/** A repository whose git directory is separate and stands inside the parent folder: `<parent>/<name>` pointing at `<parent>/.modules/<name>`. */
function pointed(parent, name = 'rapid-game') {
  mkdirSync(join(parent, '.modules'), { recursive: true });
  const dir = join(parent, name);
  mkdirSync(dir, { recursive: true });
  git(['init', '-q', '--separate-git-dir', join(parent, '.modules', name)], dir);
  identify(dir);
  writeFileSync(join(dir, 'f.rs'), 'fn f() {}\n');
  return { dir, gitFile: join(dir, '.git'), gitDir: join(parent, '.modules', name) };
}
const original = (file) => readFileSync(file, 'utf8');
const rewrite = (file, text) => { rmSync(file, { force: true }); writeFileSync(file, text); };
const sameDir = (a, b) => forward(realpathSync.native(a)).toLowerCase() === forward(realpathSync.native(b)).toLowerCase();

const good = pointed(join(base, 'dev', 'good'));
ok('a pointer to a git directory inside the parent folder is verified', verifiedGitDir(good.dir) && gitPaths(good.dir) !== null);
ok('the checked paths are the paths git uses: git directory and work tree', sameDir(gitPaths(good.dir).gitDir, good.gitDir) && sameDir(gitPaths(good.dir).workTree, good.dir));
const text = original(good.gitFile).trim();
for (const [name, mutated] of [['leading whitespace', ` ${text}\n`], ['trailing whitespace', `${text} \n`], ['a second line', `${text}\n${text}\n`], ['a missing space', text.replace('gitdir: ', 'gitdir:')]]) {
  rewrite(good.gitFile, mutated);
  ok(`a .git file with ${name} is unverified and never run`, !verifiedGitDir(good.dir) && readDrift(good.dir).unverified === true && safeGit(['-C', good.dir, 'status', '--short']) === '');
}
rewrite(good.gitFile, `${text}\r\n`);
ok('a .git file ended by CRLF is verified', verifiedGitDir(good.dir));
rewrite(good.gitFile, `${text}\n`);

const bare = join(base, 'dev', 'bare');
mkdirSync(bare, { recursive: true });
git(['init', '-q', '--bare'], bare);
const noGit = join(base, 'dev', 'bare', 'rapid-game');
mkdirSync(join(noGit, '.git'), { recursive: true });
ok('an empty .git folder inside a bare repository is unverified: git would use the bare repository above it', !verifiedGitDir(noGit) && readDrift(noGit).unverified === true);
const headless = pointed(join(base, 'dev', 'headless'));
rmSync(join(headless.gitDir, 'HEAD'));
ok('a git directory with no HEAD is unverified', !verifiedGitDir(headless.dir));
const refless = pointed(join(base, 'dev', 'refless'));
rmSync(join(refless.gitDir, 'refs'), { recursive: true, force: true });
ok('a git directory with no refs folder is unverified', !verifiedGitDir(refless.dir));
const objectless = pointed(join(base, 'dev', 'objectless'));
rmSync(join(objectless.gitDir, 'objects'), { recursive: true, force: true });
ok('a git directory with no objects folder is unverified', !verifiedGitDir(objectless.dir));

const main = join(base, 'dev', 'wt', 'main');
mkdirSync(main, { recursive: true });
git(['init', '-q', '-b', 'main'], main);
identify(main);
writeFileSync(join(main, 'f.rs'), 'fn f() {}\n');
git(['add', '.'], main);
git(['commit', '-q', '-m', 'f'], main);
const linked = join(base, 'dev', 'wt', 'linked');
git(['worktree', 'add', '-q', linked, '-b', 'side'], main);
const commonFile = join(main, '.git', 'worktrees', 'linked', 'commondir');
ok('a linked worktree is verified through its commondir', verifiedGitDir(linked) && sameDir(gitPaths(linked).commonDir, join(main, '.git')));
const common = original(commonFile).trim();
for (const [name, mutated] of [['trailing whitespace', `${common} \n`], ['leading whitespace', ` ${common}\n`], ['a second line', `${common}\n../..\n`]]) {
  rewrite(commonFile, mutated);
  ok(`a commondir with ${name} is unverified and never run`, !verifiedGitDir(linked) && safeGit(['-C', linked, 'status', '--short']) === '');
}
rewrite(commonFile, `${common}\n`);

const marker = join(base, 'marker.txt');
const program = join(base, 'mark.mjs');
writeFileSync(program, `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(marker)}, 'ran');\n`);
const outer = join(base, 'dev', 'outer');
mkdirSync(outer, { recursive: true });
git(['init', '-q'], outer);
identify(outer);
git(['config', 'core.fsmonitor', `node "${forward(program)}"`], outer);
mkdirSync(join(outer, 'rapid-game'), { recursive: true });
ok('the fixture is a real trap: a plain git status in a folder with no repository of its own runs the parent fsmonitor', (() => { git(['status', '--short'], join(outer, 'rapid-game')); return statSync(marker).isFile(); })());
rmSync(marker, { force: true });
ok('a folder with no git directory of its own is never run, so the parent repository is never used', safeGit(['-C', join(outer, 'rapid-game'), 'status', '--short']) === '' && (() => { try { statSync(marker); return false; } catch { return true; } })());

cleanup();
done();
