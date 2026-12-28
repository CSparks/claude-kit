#!/usr/bin/env node
// Filing a kit ticket (KIT-T2511): the open ticket found by shape is the one a whole read of the store finds, and no
// store file is opened again while it is unchanged. KIT_DEDUP_STORE=<a copy of a store> also compares every shape in it.
// Run: node scripts/kit-bug-dedup.test.mjs

import fs from 'node:fs';
import { syncBuiltinESMExports } from 'node:module';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { cleanup, tmpDir } from '../hooks/test-harness.mjs';

const opened = [];
const realRead = fs.readFileSync;
fs.readFileSync = (path, ...rest) => {
  opened.push(String(path));
  return realRead(path, ...rest);
};
syncBuiltinESMExports();
process.env.CLAUDE_KIT_CACHE_DIR = tmpDir('kit-cache-');
const { fileKitBug, openKitBugFor } = await import('./kit-bug.mjs');
const { scanStores } = await import('./id-utils.mjs');

let pass = 0;
let fail = 0;
function test(name, fn) {
  try { fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const store = tmpDir('kit-dedup-');
const dir = join(store, '.ai', 'tickets');
fs.mkdirSync(join(dir, 'archive'), { recursive: true });
fs.writeFileSync(join(store, '.ai', 'config.yml'), realRead(new URL('../.ai/config.yml', import.meta.url), 'utf8'));
const put = (name, shape, status = 'todo', id = name.slice(0, 7)) =>
  fs.writeFileSync(join(dir, name), `---\nid: ${id}\nstatus: ${status}\n---\n\nkit-bug-shape: ${shape}\n`);

/** What a read of every ticket finds: the first open one of the shape, in folder order. */
function wholeRead(root, shape) {
  const folder = join(root, '.ai', 'tickets');
  for (const name of fs.readdirSync(folder).filter((n) => n.endsWith('.md') && !n.startsWith('_') && n !== 'INDEX.md')) {
    const text = realRead(join(folder, name), 'utf8');
    const found = /^kit-bug-shape:\s*(.+)$/m.exec(text);
    if (found && found[1].trim() === shape && !/^status:\s*(?:review|done|superseded)\b/m.test(text)) return join(folder, name);
  }
  return null;
}
const same = (root, shape) => assert.equal(openKitBugFor(root, shape)?.path ?? null, wholeRead(root, shape), shape);

put('KIT-T01-closed.md', 'two', 'done');
put('KIT-T02-first.md', 'two');
put('KIT-T03-second.md', 'two');
put('KIT-T04-review.md', 'gone', 'review');
put('INDEX.md', 'listed');
put('_TEMPLATE.md', 'listed');
put(join('archive', 'KIT-T05-old.md'), 'archived');
for (let n = 10; n < 60; n++) put(`KIT-T${n}-filler.md`, `filler:${n}`);
const SHAPES = ['two', 'gone', 'listed', 'archived', 'filler:42', 'none'];
// Everything filed here goes to the fixture store, never the real one.
process.env.CLAUDE_KIT_BUG_STORE = store;

test('the open ticket of a shape is the one a whole read finds, also after tickets change', () => {
  SHAPES.forEach((shape) => same(store, shape));
  put('KIT-T02-first.md', 'two', 'done');
  same(store, 'two');
  put('KIT-T04-review.md', 'gone', 'todo');
  same(store, 'gone');
  put('KIT-T60-late.md', 'late');
  same(store, 'late');
  fs.rmSync(join(dir, 'KIT-T60-late.md'));
  same(store, 'late');
});

test('a changed id and a new file are seen by the next scan', () => {
  const ids = () => scanStores(store).map((item) => item.id);
  ids();
  put('KIT-T10-filler.md', 'filler:10', 'todo', 'KIT-T9000');
  put('KIT-T61-new.md', 'new');
  assert.ok(ids().includes('KIT-T9000') && ids().includes('KIT-T61'), ids().join(' '));
});

test('filing a new ticket opens no store file twice', () => {
  opened.length = 0;
  assert.equal(fileKitBug({ shape: 'brand:new', title: 'a brand new fault' }).created, true);
  const times = new Map();
  for (const path of opened.filter((p) => p.startsWith(dir) && p.includes('filler'))) times.set(path, (times.get(path) || 0) + 1);
  const most = Math.max(0, ...times.values());
  assert.ok(most <= 1, `an unchanged ticket was opened ${most} times in one filing`);
});

if (process.env.KIT_DEDUP_STORE) {
  test('every shape of the given store finds the same ticket', () => {
    const root = process.env.KIT_DEDUP_STORE;
    const folder = join(root, '.ai', 'tickets');
    const shapes = new Set(fs.readdirSync(folder).filter((n) => n.endsWith('.md')).map((n) => /^kit-bug-shape:\s*(.+)$/m.exec(realRead(join(folder, n), 'utf8'))?.[1].trim()).filter(Boolean));
    shapes.forEach((shape) => same(root, shape));
    console.log(`        ${shapes.size} shapes compared`);
  });
}

cleanup();
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
