#!/usr/bin/env node
// t-decision-note.test.mjs — `t decide` and `t revise` keep the SESSION.md anchor themselves (KIT-T2541).
// Run: node scripts/t-decision-note.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { recordDecision } from './t-decide.mjs';
import { reviseDecision } from './t-revise.mjs';

process.env.KIT_USER = 'chris';

const CLI = fileURLToPath(new URL('./t.mjs', import.meta.url));
const ANCHOR = '# SESSION\n\n## State\n\n- [2026-11-01 09:00] earlier work\n';
let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };
const dirs = [];

function store() {
  const root = mkdtempSync(join(tmpdir(), 'kit-note-'));
  dirs.push(root);
  mkdirSync(join(root, '.ai', 'decisions'), { recursive: true });
  const key = `Z${Math.random().toString(36).slice(2, 7).toUpperCase()}`;
  writeFileSync(join(root, '.ai', 'config.yml'), `ids:\n  key: "${key}"\n  pad: 3\n`);
  const anchor = join(root, '.ai', 'SESSION.md');
  writeFileSync(anchor, ANCHOR);
  const file = join(root, 'draft.md');
  writeFileSync(file, '---\ntitle: Anchor follows decisions\nsummary: one line\n---\n\n**Decision:** Ship it.\n\n**Why:** Chris: "That should be policy."\n');
  return { root, key, anchor, file, read: () => readFileSync(anchor, 'utf8') };
}

const lines = (s, id) => s.read().split('\n').filter((l) => l.includes(`${id}:`));
const at = (time) => new Date(`2026-12-29T${time}:00Z`);
const t = (s, ...args) => spawnSync(process.execPath, [CLI, ...args, '--root', s.root], { encoding: 'utf8' });

try {
  ok('t decide and t revise say they noted the anchor, and a revise adds its own dated line', () => {
    const s = store();
    const decided = t(s, 'decide', '--file', s.file);
    assert.equal(decided.status, 0, decided.stderr);
    const id = `${s.key}-D001`;
    assert.match(decided.stdout, new RegExp(`session: \\.ai/SESSION\\.md noted "decided ${id}: Anchor follows decisions"; previous kept at \\.ai/\\.session-backups/`));
    const revised = t(s, 'revise', id, '--status-to', 'superseded');
    assert.equal(revised.status, 0, revised.stderr);
    assert.match(revised.stdout, new RegExp(`session: \\.ai/SESSION\\.md noted "revised ${id}: Anchor follows decisions"; previous kept at `));
    assert.equal(lines(s, id).length, 2);
    assert.match(lines(s, id)[0], new RegExp(`^- \\[\\d{4}-\\d\\d-\\d\\d \\d\\d:\\d\\d\\] revised ${id}: `));
    assert.ok(s.read().includes('- [2026-11-01 09:00] earlier work'), 'nothing deleted');
  });

  ok('a revise that changes nothing adds no line', () => {
    const s = store();
    const { id } = recordDecision(s.root, readFileSync(s.file, 'utf8'));
    reviseDecision(s.root, id, { status: 'open', now: at('10:00') });
    const before = s.read();
    reviseDecision(s.root, id, { status: 'open', now: at('12:00') });
    assert.equal(s.read(), before);
  });

  ok('revises of one decision within an hour keep one line, rewritten; a later one adds a line', () => {
    const s = store();
    const { id } = recordDecision(s.root, readFileSync(s.file, 'utf8'));
    const revisions = () => lines(s, id).filter((l) => l.includes(' revised '));
    reviseDecision(s.root, id, { status: 'open', now: at('10:00') });
    reviseDecision(s.root, id, { summary: 'two lines', now: at('10:40') });
    assert.deepEqual(revisions(), [`- [2026-12-29 10:40] revised ${id}: Anchor follows decisions`]);
    const old = new Date('2026-01-01T00:00:00Z');
    utimesSync(s.anchor, old, old);
    reviseDecision(s.root, id, { summary: 'three lines', now: at('10:40') });
    assert.equal(revisions().length, 1);
    assert.ok(statSync(s.anchor).mtimeMs > old.getTime(), 'the same line is still a write the Stop check sees');
    reviseDecision(s.root, id, { summary: 'four lines', now: at('12:00') });
    assert.equal(revisions().length, 2);
  });

  ok('an unwritable anchor keeps the revise and says the note is missing', () => {
    const s = store();
    const { id } = recordDecision(s.root, readFileSync(s.file, 'utf8'));
    rmSync(s.anchor);
    mkdirSync(s.anchor);
    const r = t(s, 'revise', id, '--status-to', 'superseded');
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stderr, new RegExp(`the anchor note for ${id} is missing`));
    const [name] = readdirSync(join(s.root, '.ai', 'decisions'));
    assert.match(readFileSync(join(s.root, '.ai', 'decisions', name), 'utf8'), /\nstatus: superseded\n/);
  });

  console.log(`t-decision-note: ${passed} passed`);
} finally {
  for (const d of dirs) rmSync(d, { recursive: true, force: true });
}
