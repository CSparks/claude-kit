#!/usr/bin/env node
// md-repair.test.mjs — the repair listing finds the items whose backtick count differs from their version before the cleanup, reading
// git for the named files only and writing no store file (KIT-T1900). Run: node scripts/md-repair.test.mjs

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { backtickCount, cleanupEdits, originalBody, repairProject } from './md-repair.mjs';

let passed = 0;
const ok = async (name, fn) => { await fn(); passed += 1; console.log(`  ok    ${name}`); };

const root = mkdtempSync(join(tmpdir(), 'kit-md-repair-'));
const aiDir = join(root, '.ai');
const git = (...args) => execFileSync('git', ['-C', aiDir, '-c', 'user.email=t@t', '-c', 'user.name=t', '-c', 'commit.gpgsign=false', ...args], { encoding: 'utf8' }).trim();
const EDIT = '- [2026-12-10 12:00] (edit) Body replaced';
const item = (id, body, history = '') => `---\nid: ${id}\ntitle: t\n---\n\n${body}\n\n## History\n- [2026-11-01 09:00] (created) x${history ? `\n${history}` : ''}\n`;
const write = (file, text) => writeFileSync(join(aiDir, 'decisions', file), text);
const commit = (note) => { git('add', '-A'); git('commit', '-qm', note); };

try {
  mkdirSync(join(aiDir, 'decisions'), { recursive: true });
  writeFileSync(join(aiDir, 'config.yml'), 'ids:\n  key: "ZR"\n  pad: 3\n');
  git('init', '-q');
  write('ZR-D001-a.md', item('ZR-D001', 'Path crates/rdg-world/src/stage.rs here.'));
  write('ZR-D002-b.md', item('ZR-D002', 'plain `a` text one sentence. another sentence.'));
  write('ZR-D004-d.md', item('ZR-D004', 'untouched `x`'));
  commit('original');
  write('ZR-D001-a.md', item('ZR-D001', 'Path crates/`rdg-world`/src/stage.rs here.', EDIT));
  write('ZR-D002-b.md', item('ZR-D002', 'plain `a` text one sentence.\n\nanother sentence.', EDIT));
  commit('first cleanup');
  write('ZR-D001-a.md', item('ZR-D001', 'Path crates/`rdg-world`/src/stage.rs\n\nhere.', `${EDIT}\n${EDIT}`));
  commit('second cleanup');
  write('ZR-D001-a.md', item('ZR-D001', 'Path crates/`rdg-world`/src/stage.rs\n\nhere. ', `${EDIT}\n${EDIT}\n${EDIT}`));
  commit('third cleanup');
  write('ZR-D003-c.md', item('ZR-D003', 'born cleaned `a`', EDIT));
  commit('born after');

  await ok('backtickCount and cleanupEdits count what they name, honouring the since date', () => {
    assert.equal(backtickCount('a `b` c ``'), 4);
    assert.equal(cleanupEdits(`${EDIT}\n- [2026-11-30 10:00] (edit) Notes replaced\n- [2026-12-11 08:00] (edit) Plan replaced`, '2026-12-10'), 2);
    assert.equal(cleanupEdits('- [2026-12-10 12:00] (comment) x', '2026-12-10'), 0);
  });

  await ok('originalBody walks past three commits to the version with no cleanup edit; a file born after the cleanup has none', async () => {
    const found = await originalBody(join(aiDir, 'decisions', 'ZR-D001-a.md'), '2026-12-10');
    assert.match(found.region, /crates\/rdg-world\/src\/stage\.rs here\./);
    assert.equal(await originalBody(join(aiDir, 'decisions', 'ZR-D003-c.md'), '2026-12-10'), null);
  });

  await ok('repairProject lists only the damaged item with both counts and its earlier body, counts the rest, writes no store file', async () => {
    const before = readdirSync(join(aiDir, 'decisions')).map((f) => readFileSync(join(aiDir, 'decisions', f), 'utf8'));
    const report = await repairProject({ name: 'zr', aiDir }, { since: '2026-12-10' });
    assert.equal(report.touched, 3);
    assert.deepEqual(report.damaged.map((d) => [d.id, d.before, d.now]), [['ZR-D001', 0, 2]]);
    assert.equal(report.damaged[0].original, 'Path crates/rdg-world/src/stage.rs here.\n');
    assert.deepEqual(report.noEarlierVersion, ['ZR-D003']);
    assert.deepEqual(report.failed, []);
    assert.deepEqual(readdirSync(join(aiDir, 'decisions')).map((f) => readFileSync(join(aiDir, 'decisions', f), 'utf8')), before);
  });
  console.log(`${passed} passed`);
} finally {
  rmSync(root, { recursive: true, force: true });
}
