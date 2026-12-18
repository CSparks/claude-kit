// Fixture for the land-patch tests (KIT-T2069): a checkout on main with three tracked files, and a backup folder beside it holding
// a patch that changes all three, two untracked files and a manifest.txt that vouches for each.
//
//   scenario({ localEdit, tracked, changed, untracked }) -> { d, unit, patch, untracked }   d: the checkout; unit: the backup folder;
//     tracked, changed and untracked are { path: text } maps (the defaults below); localEdit commits a different change to
//     src/a.mjs in d first (a conflict for the patch)
//   writeManifest(unit, relFiles)                              (re)writes manifest.txt for the listed files of the backup folder
//   runVerb(d, argv, trust) -> { code, out, err }             land-patch run in-process from d; every backup folder made here is a
//                                                             trusted root and the clock reads two hours on, unless `trust` says otherwise
//   backupRoots                                               the trusted roots so far

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { createHash } from 'node:crypto';
import { git, identify, repo, tmpDir } from './test-harness.mjs';
import { landPatch } from '../scripts/land-patch.mjs';

export const backupRoots = [];
const TWO_HOURS_MS = 2 * 60 * 60 * 1000;
export const TRACKED ={ 'src/a.mjs': 'export const a = 1;\n', 'src/b.mjs': 'export const b = 2;\n', 'docs/c.md': 'c one\n' };
export const CHANGED = { 'src/a.mjs': 'export const a = 11;\n', 'src/b.mjs': 'export const b = 22;\n', 'docs/c.md': 'c two\n' };
export const UNTRACKED = { 'src/new.mjs': 'export const n = 1;\n', 'docs/new.md': 'new doc\n' };

const put = (root, rel, text) => {
  mkdirSync(dirname(join(root, rel)), { recursive: true });
  writeFileSync(join(root, rel), text);
};

export function writeManifest(unit, relFiles) {
  const lines = relFiles.map((rel) => `${createHash('sha256').update(readFileSync(join(unit, rel))).digest('hex')} *./${rel}`);
  writeFileSync(join(unit, 'manifest.txt'), `${lines.join('\n')}\n`);
}

export function scenario({ localEdit = false, tracked = TRACKED, changed = CHANGED, untracked = UNTRACKED } = {}) {
  const d = identify(repo());
  git(['config', 'core.autocrlf', 'false'], d);
  mkdirSync(join(d, '.ai'));
  Object.entries(tracked).forEach(([rel, text]) => put(d, rel, text));
  git(['add', '-A'], d);
  git(['commit', '-q', '-m', 'seed'], d);
  git(['branch', '-M', 'main'], d);
  Object.entries(changed).forEach(([rel, text]) => put(d, rel, text));
  const diff = git(['diff', 'HEAD', '--binary'], d);
  git(['checkout', '-q', '--', '.'], d);
  const backups = tmpDir('land-backup-');
  backupRoots.push(backups);
  const unit = join(backups, '2026-12-17', 'unit');
  mkdirSync(unit, { recursive: true });
  writeFileSync(join(unit, 'tracked.patch'), diff);
  Object.entries(untracked).forEach(([rel, text]) => put(join(unit, 'untracked'), rel, text));
  writeManifest(unit, ['tracked.patch', ...Object.keys(untracked).map((rel) => `untracked/${rel}`)]);
  if (localEdit) {
    put(d, 'src/a.mjs', 'export const a = 2;\n');
    git(['commit', '-q', '-am', 'local change'], d);
  }
  return { d, unit, patch: join(unit, 'tracked.patch'), untracked: join(unit, 'untracked') };
}

export function runVerb(d, argv, trust = {}) {
  let out = '';
  let err = '';
  const code = landPatch(argv, { out: { write: (s) => { out += s; } }, err: { write: (s) => { err += s; } }, cwd: d, trust: { roots: backupRoots, now: Date.now() + TWO_HOURS_MS, ...trust } });
  return { code, out, err };
}
