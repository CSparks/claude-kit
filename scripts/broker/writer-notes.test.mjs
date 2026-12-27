// writer-notes.mjs — a `builds` call without the writer export is named from the gate's note, or refused (KIT-D232).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { namedWriter } from './writer-notes.mjs';

const RUN = 'cargo test -p x --test y';

function machine(notes) {
  const root = mkdtempSync(join(tmpdir(), 'wn-'));
  mkdirSync(join(root, 'writer-notes'));
  notes.forEach(([writer, command], at) => writeFileSync(join(root, 'writer-notes', `${at + 1}-n.json`), JSON.stringify({ writer, command })));
  return { CLAUDE_KIT_RUNTIME: root, CLAUDECODE: '1', CLAUDE_CODE_SESSION_ID: 'S1' };
}

const run = (env, value = RUN) => namedWriter({ flag: '--run', value, env });

test('the noted sender names the run once; the same call again is refused', () => {
  const env = machine([['S1|a1', `builds --run "${RUN}" --out t.txt`]]);
  assert.deepEqual(run(env), { writer: 'S1|a1' });
  assert.match(run(env).refused, /no note of this call matches/);
});

test('two writers sending one command are refused, one writer twice is named', () => {
  const command = `builds --run '${RUN}'`;
  assert.match(run(machine([['S1|a1', command], ['S1|a2', command]])).refused, /two writers/);
  assert.deepEqual(run(machine([['S1|a1', command], ['S1|a1', command]])), { writer: 'S1|a1' });
});

test('a note that does not match what builds was given refuses', () => {
  assert.match(run(machine([['S1|a1', 'builds --run "cargo test -p $CRATE"']])).refused, /no note of this call matches/);
  assert.match(run(machine([['S1|a1', `builds --run "${RUN} --release"`]])).refused, /no note/);
  assert.match(run(machine([['S2|a1', `builds --run "${RUN}"`]])).refused, /no note/);
});

test('a bare word is matched whole', () => {
  const env = machine([['S1|a1', 'builds --wait src/a.rs && ls']]);
  assert.match(namedWriter({ flag: '--wait', value: 'src/a', env }).refused, /no note/);
  assert.deepEqual(namedWriter({ flag: '--wait', value: 'src/a.rs', env }), { writer: 'S1|a1' });
});

test('a typed writer stands, and outside an agent shell or with no note of the session nothing is asked', () => {
  const env = machine([]);
  assert.deepEqual(run({ ...env, [WRITER_ENV]: 'S1|typed' }), { writer: 'S1|typed' });
  assert.deepEqual(run(env), { writer: '' });
  assert.deepEqual(run({ CLAUDE_KIT_RUNTIME: env.CLAUDE_KIT_RUNTIME }), { writer: '' });
});
