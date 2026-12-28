// t-sign.test.mjs — a decision that signs work marks the tickets it names (KIT-T1820): `t decide --signs <ids>` and `t sign <decision> <ids>`
// write `signed_by:` on each ticket and a `(signed)` History line, a decision names what it signed in `signs:`, and a decision that
// says it signs work and names tickets without --signs is told so. Orient's SIGNED, NOT BUILT block is in hooks/signed-not-built.test.mjs.
// Run: node scripts/t-sign.test.mjs

import assert from 'node:assert/strict';
import '../hooks/lib/under-test.mjs';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const T = join(dirname(fileURLToPath(import.meta.url)), 't.mjs');
const tmp = mkdtempSync(join(tmpdir(), 'kit-sign-'));
const root = join(tmp, 'p');
mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
mkdirSync(join(root, '.ai', 'decisions'), { recursive: true });
writeFileSync(join(root, '.ai', 'config.yml'), 'ids:\n  key: "SG"\n  pad: 3\nstatuses:\n  flow: [todo, doing, review, done]\n');
execFileSync('git', ['init', '-q'], { cwd: root });

let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };
const t = (...args) => {
  try { return { code: 0, out: execFileSync(process.execPath, [T, ...args, '--root', root], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }) }; } catch (e) { return { code: e.status, out: `${e.stdout || ''}${e.stderr || ''}` }; }
};
const ticket = (n, extra = '') => writeFileSync(join(root, '.ai', 'tickets', `SG-T00${n}-slice-${n}.md`), `---\nid: SG-T00${n}\ntitle: slice ${n}\ntype: feature\nstatus: todo\n${extra}---\n\n## Description\nUnsigned.\n\n## History\n- [2026-11-10 17:04] (created) feature\n`);
const read = (rel) => readFileSync(join(root, '.ai', rel), 'utf8');
const draft = (name, body) => { const f = join(tmp, name); writeFileSync(f, body); return f; };
const DRAFT = (title, decision) => `---\ntitle: ${title}\nsource: questionnaire\n---\n\n**Maintainer:** "sign it"\n\n**Decision:** ${decision}\n\n**Why:** he said so.\n`;

try {
  ticket(1); ticket(2); ticket(3);

  ok('t decide --signs stamps each named ticket with the decision id, a History line, and the decision lists them in signs:', () => {
    const r = t('decide', '--file', draft('a.md', DRAFT('Sign the first two slices', 'Slices one and two are built next.')), '--no-work', 'a signing', '--signs', 'SG-T001,SG-T002');
    assert.equal(r.code, 0, r.out);
    for (const n of [1, 2]) {
      const text = read(`tickets/SG-T00${n}-slice-${n}.md`);
      assert.match(text, /^signed_by: SG-D001$/m);
      assert.match(text, /\(signed\) SG-D001 signs this ticket/);
    }
    assert.doesNotMatch(read('tickets/SG-T003-slice-3.md'), /signed_by/);
    assert.match(read('decisions/SG-D001-sign-the-first-two-slices.md'), /^signs: SG-T001 SG-T002$/m);
  });

  ok('an unknown ticket in --signs refuses before the decision gets an id', () => {
    const r = t('decide', '--file', draft('b.md', DRAFT('Sign a ghost', 'A ghost slice is built.')), '--no-work', 'x', '--signs', 'SG-T404');
    assert.notEqual(r.code, 0);
    assert.match(r.out, /SG-T404/);
    assert.ok(!/SG-D002/.test(execFileSync('git', ['ls-files', '-o'], { cwd: root, encoding: 'utf8' })));
  });

  ok('t sign marks tickets for a decision already on disk, adds to signed_by and signs:, and a repeat adds nothing twice', () => {
    t('decide', '--file', draft('c.md', DRAFT('Every remaining slice', 'Every remaining slice is built.')), '--no-work', 'a signing');
    const first = t('sign', 'SG-D002', 'SG-T002', 'SG-T003');
    assert.equal(first.code, 0, first.out);
    assert.match(read('tickets/SG-T002-slice-2.md'), /^signed_by: SG-D001 SG-D002$/m);
    assert.match(read('tickets/SG-T003-slice-3.md'), /^signed_by: SG-D002$/m);
    assert.match(read('decisions/SG-D002-every-remaining-slice.md'), /^signs: SG-T002 SG-T003$/m);
    t('sign', 'SG-D002', 'SG-T003');
    assert.equal((read('tickets/SG-T003-slice-3.md').match(/\(signed\) SG-D002/g) || []).length, 1);
  });

  ok('t sign refuses an unknown decision or ticket and says its usage with no arguments', () => {
    assert.notEqual(t('sign', 'SG-D099', 'SG-T001').code, 0);
    assert.notEqual(t('sign', 'SG-D002', 'SG-T404').code, 0);
    assert.match(t('sign').out, /usage: t sign <decision-id> <ticket-id\.\.\.>/);
  });

  ok('a decision that says it signs work and names a ticket without --signs prints the t sign step', () => {
    ticket(4);
    const r = t('decide', '--file', draft('d.md', DRAFT('Next bill signed', 'Chris signed SG-T004 for the next bill.')), '--no-work', 'a signing');
    assert.equal(r.code, 0, r.out);
    assert.match(r.out, /t sign SG-D003 SG-T004/);
    assert.doesNotMatch(read('tickets/SG-T004-slice-4.md'), /signed_by/);
  });

  ok('control: a decision that names a ticket without saying it signs prints no hint', () => {
    const r = t('decide', '--file', draft('e.md', DRAFT('Order of slices', 'SG-T004 is built after SG-T001.')), '--no-work', 'ordering only');
    assert.equal(r.code, 0, r.out);
    assert.doesNotMatch(r.out, /t sign/);
  });
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
console.log(`t-sign: ${passed} passed, 0 failed`);
