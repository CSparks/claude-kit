#!/usr/bin/env node
// signed-not-built.test.mjs — orient lists tickets a decision signed (`signed_by:`) that are not built, one line each, as a notice
// that never starts work (KIT-T1820, KIT-D132); a ticket a later decision paused is still listed.
// Run: node hooks/signed-not-built.test.mjs

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const tmp = mkdtempSync(join(tmpdir(), 'kit-signed-'));
process.env.CLAUDE_KIT_CACHE_DIR = join(tmp, 'cache');
const { cleanup, hook } = await import('../test-harness.mjs');
const { SIGNED_HEADER, signedNotBuilt, signedNotBuiltLines } = await import('./lib/orient/signed-not-built.mjs');
const { fitOrientation } = await import('./lib/orient-budget.mjs');

let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };

const root = join(tmp, 'p');
const dir = join(root, '.ai', 'tickets');
mkdirSync(dir, { recursive: true });
const ticket = (n, { status = 'todo', signedBy = 'SG-D001', title = `slice ${n}` } = {}) => writeFileSync(
  join(dir, `SG-T${String(n).padStart(3, '0')}-slice.md`),
  `---\nid: SG-T${String(n).padStart(3, '0')}\ntitle: ${title}\ntype: feature\nstatus: ${status}\n${signedBy ? `signed_by: ${signedBy}\n` : ''}---\n\n## Description\nsigned_by: SG-D009 (text, never a field)\n`,
);

try {
  ticket(1, { title: 'motif collection', signedBy: 'SG-D001 SG-D002' });
  ticket(2, { status: 'doing' });
  ticket(3, { status: 'blocked' });
  ticket(4, { status: 'review' });
  ticket(5, { status: 'done' });
  ticket(6, { status: 'superseded' });
  ticket(7, { signedBy: '' });

  ok('a signed ticket that is not built is listed, whatever its open status: todo, doing, or paused (blocked)', () => {
    assert.deepEqual(signedNotBuilt(root).map((t) => [t.id, t.status]), [['SG-T001', 'todo'], ['SG-T002', 'doing'], ['SG-T003', 'blocked']]);
  });

  ok('controls: built (review, done), superseded and unsigned tickets are not listed, and a signed_by line in the body is never a field', () => {
    const ids = signedNotBuilt(root).map((t) => t.id);
    for (const id of ['SG-T004', 'SG-T005', 'SG-T006', 'SG-T007']) assert.ok(!ids.includes(id), id);
  });

  ok('one line each: id, status, title and the signing decisions, under a header that says it is a notice', () => {
    const lines = signedNotBuiltLines(signedNotBuilt(root));
    assert.equal(lines[0], SIGNED_HEADER);
    assert.match(SIGNED_HEADER, /notice/i);
    assert.ok(lines.includes('  SG-T001 [todo] motif collection — signed by SG-D001 SG-D002'));
    assert.ok(lines.includes('  SG-T003 [blocked] slice 3 — signed by SG-D001'));
  });

  ok('more than six are cut to a "+N more" tail, and nothing waiting prints nothing', () => {
    const many = Array.from({ length: 9 }, (_, n) => ({ id: `SG-T${n}`, status: 'todo', title: 't', signedBy: 'SG-D001' }));
    assert.match(signedNotBuiltLines(many).join('\n'), /\+3 more/);
    assert.deepEqual(signedNotBuiltLines([]), []);
  });

  ok('the block is shortened to a count and one command when orient is over budget', () => {
    const rows = Array.from({ length: 6 }, (_, n) => `  SG-T${n} [todo] a signed slice with a title of some length — signed by SG-D001`);
    const filler = Array.from({ length: 60 }, (_, n) => `  filler line ${n} ${'x'.repeat(100)}`);
    const text = [SIGNED_HEADER, ...rows, '', '--- OPEN, awaiting a bill of work', ...filler].join('\n');
    const fit = fitOrientation(text, { budget: 700 });
    assert.match(fit.text, /--- SIGNED, NOT BUILT[^\n]*\n(?:  [^\n]*\n){0,2}  … \(\+\d+ lines\) — `/);
  });

  ok('orient prints the block for an adopted repo, beside the other notices', () => {
    const repo = join(tmp, 'repo');
    mkdirSync(join(repo, '.ai', 'tickets'), { recursive: true });
    execFileSync('git', ['init', '-q'], { cwd: repo });
    writeFileSync(join(repo, '.ai', 'config.yml'), 'ids:\n  key: "OR"\n  pad: 3\n');
    writeFileSync(join(repo, '.ai', 'tickets', 'OR-T001-motifs.md'), '---\nid: OR-T001\ntitle: motif collection\ntype: feature\nstatus: todo\nsigned_by: OR-D001\n---\n\n## Description\nUnsigned.\n');
    const r = hook('orient.mjs', {}, repo, { CLAUDE_KIT_CACHE_DIR: join(tmp, 'cache2'), CLAUDE_KIT_BUG_STORE: join(tmp, 'no-kit-store') });
    assert.match(r.out, /SIGNED, NOT BUILT[\s\S]*OR-T001 \[todo\] motif collection — signed by OR-D001/, r.out.slice(0, 400));
  });
} finally {
  rmSync(tmp, { recursive: true, force: true });
  cleanup();
}
console.log(`signed-not-built: ${passed} passed, 0 failed`);
