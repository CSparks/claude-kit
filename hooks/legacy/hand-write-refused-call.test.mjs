// A shell call a PreToolUse hook blocked never ran (KIT-T1961): the snapshot hand-write-detect took beside the blocking hook
// holds no file at commit, whichever hook spoke first. A call that ran and left its snapshot (no Post), and a real hand write by
// a later call, still hold.
// Run: node hooks/hand-write-refused-call.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';

import { ENV, cleanup, reporter, hookFile } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-refused-call');

try {
  const { state, spawnHook, commit, fresh, rewrite, call } = handWriteHarness();
  const env = { ...ENV, CLAUDE_KIT_TURN_STATE: state };
  const COPY = 'cp notes.txt src/a.mjs';
  const pre = (id, command = COPY) => ({ hook_event_name: 'PreToolUse', session_id: 'S1', tool_name: 'Bash', tool_use_id: id, tool_input: { command } });
  const blockingHook = (d, input) => spawnSync(process.execPath, [hookFile('compat-run.mjs'), 'source-shell-gate.mjs'], { input: JSON.stringify(input), cwd: d, encoding: 'utf8', env });
  const held = (d) => commit(d, 'S1', ['src/a.mjs']).out.includes('KIT-T706');
  const edited = (d) => writeFileSync(join(d, 'src', 'a.mjs'), 'export const a = 7;\n');

  const afterSnapshot = fresh();
  spawnHook('hand-write-detect.mjs', pre('r1'), afterSnapshot);
  ok('the copy onto a source file is refused by the source-shell-write gate', blockingHook(afterSnapshot, pre('r1')).status === 2);
  edited(afterSnapshot);
  ok('a refused call (snapshot taken before the refusal) holds no commit', !held(afterSnapshot));

  const beforeSnapshot = fresh();
  ok('the same refusal, first', blockingHook(beforeSnapshot, pre('r2')).status === 2);
  spawnHook('hand-write-detect.mjs', pre('r2'), beforeSnapshot);
  edited(beforeSnapshot);
  ok('a refused call (snapshot taken after the refusal) holds no commit', !held(beforeSnapshot));

  const ran = fresh();
  spawnHook('hand-write-detect.mjs', pre('r3'), ran);
  edited(ran);
  ok('CONTROL: a call that ran and left its snapshot with no Post still holds the commit', held(ran));

  const mixed = fresh();
  spawnHook('hand-write-detect.mjs', pre('r4'), mixed);
  blockingHook(mixed, pre('r4'));
  const r = call(mixed, 'S1', 'node scratch.js', () => rewrite(mixed, "fs.writeFileSync(p, 'export const a = 9;\\n')"));
  ok('a real hand write by a later call is still caught beside the refused one', r.status === 2 && r.stderr.includes('src/a.mjs'));
  ok('and holds the commit', held(mixed));

  const quiet = fresh();
  const readOnly = { ...pre('r5', 'ls'), tool_name: 'Read' };
  spawnHook('hand-write-detect.mjs', pre('r5'), quiet);
  blockingHook(quiet, readOnly);
  edited(quiet);
  ok('CONTROL: a block of a tool that is no shell call notes nothing, the snapshot still holds', held(quiet));
} finally {
  cleanup();
}

done();
