#!/usr/bin/env node
// t files (KIT-T1763): the verb that sets a ticket's `files:` list, which the land-alert open-bug check reads (KIT-T1759).
// Run: node scripts/t-files.test.mjs

import assert from 'node:assert/strict';
import '../hooks/lib/under-test.mjs';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { listField, splitFrontmatter } from './frontmatter.mjs';
import { openBugsReaching } from '../hooks/lib/open-bugs-reaching.mjs';
import { execFileSync } from 'node:child_process';

const T = join(dirname(fileURLToPath(import.meta.url)), 't.mjs');
let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };

const root = mkdtempSync(join(tmpdir(), 'kit-files-'));
mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
writeFileSync(join(root, '.ai', 'config.yml'), 'statuses:\n  flow: [todo, doing, review, done]\nuat:\n  default: none\nids:\n  key: "FI"\n  pad: 3\n');
const ticketPath = join(root, '.ai', 'tickets', 'FI-T001-crash.md');
writeFileSync(ticketPath, '---\nid: FI-T001\ntitle: Dragging a kit crashed the app\ntype: bug\nstatus: todo\npriority: high\nlabels: []\nlinks: []\nfiles: []\n---\n\n## Description\nSilent crash.\n\n## History\n- [2026-12-04 10:00] (created) bug\n');

const runT = (...args) => spawnSync(process.execPath, [T, '--root', root, ...args], { encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_REFRESH_TIMEOUT_MS: '5000' } });
const files = () => listField(splitFrontmatter(readFileSync(ticketPath, 'utf8')).fm, 'files');
const SAMPLE = 'src/machines/sample/SampleMachineBase.cpp';
const DROP = 'src/ui/tracks/DrumKitDialogs.cpp';

ok('t files <id> <path...> sets the list to exactly those paths and stamps History', () => {
  const r = runT('files', 'FI-T001', SAMPLE, DROP);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(files(), [SAMPLE, DROP]);
  assert.match(readFileSync(ticketPath, 'utf8'), /\(files\) set 2 paths, list now 2$/m);
  runT('files', 'FI-T001', DROP);
  assert.deepEqual(files(), [DROP], 'without a flag a second call replaces the list');
});

ok('--add joins paths once; --remove drops them; a path not held is refused', () => {
  runT('files', 'FI-T001', '--add', SAMPLE, DROP);
  assert.deepEqual(files(), [DROP, SAMPLE]);
  assert.equal(runT('files', 'FI-T001', '--remove', SAMPLE).status, 0);
  assert.deepEqual(files(), [DROP]);
  const missing = runT('files', 'FI-T001', '--remove', SAMPLE);
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /does not list/);
  assert.deepEqual(files(), [DROP], 'a refused call changes nothing');
});

ok('refusals: no path, both flags, a comma in a path, an unknown id', () => {
  assert.equal(runT('files', 'FI-T001').status, 2);
  assert.match(runT('files', 'FI-T001', '--add', '--remove', SAMPLE).stderr, /exclusive/);
  assert.match(runT('files', 'FI-T001', 'a,b.cpp').stderr, /comma or bracket/);
  assert.notEqual(runT('files', 'FI-T999', SAMPLE).status, 0);
});

ok('the list the verb writes is what the land-alert open-bug check matches against', () => {
  runT('files', 'FI-T001', DROP);
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' });
  git('init', '-q');
  git('config', 'user.email', 'test@example.com');
  git('config', 'user.name', 'Test');
  git('config', 'core.autocrlf', 'false');
  mkdirSync(join(root, 'src', 'ui', 'tracks'), { recursive: true });
  writeFileSync(join(root, DROP), 'x\n');
  git('add', '-A');
  git('commit', '-q', '-m', 'FI-T002: ensembles');
  const sha = git('rev-parse', 'HEAD').trim();
  assert.deepEqual(openBugsReaching(root, [sha]).map((b) => b.id), ['FI-T001']);
  runT('files', 'FI-T001', '--remove', DROP);
  runT('files', 'FI-T001', 'src/other/Unrelated.cpp');
  assert.deepEqual(openBugsReaching(root, [sha]), [], 'negative control: a list naming another file does not match');
});

console.log(`t-files: ${passed} passed`);
