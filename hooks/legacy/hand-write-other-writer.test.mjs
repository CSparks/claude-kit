// A file whose last save is a recorded Edit or Write of any writer is charged to no shell call, in the notice and at
// commit (KIT-T2212): the recorder's entry alone says so, with or without a matching pre-write prediction. A save after
// that record, even of the same bytes, is still a hand write.
// Run: node hooks/hand-write-other-writer.test.mjs

import { utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, git, reporter } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-other-writer');

const EDITED = 'export const a = 7;\n';
const REL = 'src/a.mjs';
const SID = 'S';
const READ_ONLY = 'node -e "console.log(1)"';
const MINUTE_MS = 60 * 1000;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

try {
  const h = handWriteHarness();
  process.env.CLAUDE_KIT_TURN_STATE = h.state;
  const { hashOf, recordPredictedWrite, recordToolWrite, writerId } = await import('../lib/tool-writes.mjs');
  const { addHandWrites, handWrites } = await import('../lib/hand-writes.mjs');
  const { contentHashOf } = await import('../lib/shell-snapshot.mjs');

  const rootOf = (d) => git(['rev-parse', '--show-toplevel'], d).trim();
  const save = (d, text, agoMs = 0) => {
    writeFileSync(join(d, REL), text);
    const at = new Date(Date.now() - agoMs);
    if (agoMs) utimesSync(join(d, REL), at, at);
  };
  // The PostToolUse recorder's entry for the content on disk, `agoMs` ago, with no pre-write prediction beside it.
  const record = (d, agoMs = 0) => recordToolWrite(rootOf(d), REL, contentHashOf(d, REL), Date.now() - agoMs, writerId(SID, 'agB'));
  let id = 0;
  const readerCall = (d, action) => {
    const base = { session_id: SID, agent_id: 'agA', tool_use_id: `c${++id}`, tool_input: { command: READ_ONLY } };
    h.spawnHook('hand-write-detect.mjs', { ...base, hook_event_name: 'PreToolUse' }, d);
    action();
    return h.spawnHook('hand-write-detect.mjs', { ...base, hook_event_name: 'PostToolUse', tool_response: {} }, d);
  };
  const passes = (d) => h.commit(d, SID, [REL]).code === 0;

  const earlier = h.fresh();
  const earlierRun = readerCall(earlier, () => {
    save(earlier, EDITED, 2 * MINUTE_MS);
    record(earlier, MINUTE_MS);
  });
  ok('a file saved and recorded before the call was seen is not the call\'s hand write', earlierRun.status === 0 && !earlierRun.stderr.includes('HAND WRITE'));

  // The order the ledger showed for stock_rack.rhai: earlier saves each predicted and recorded, then a save with no
  // prediction that the call flags before the writer's recorder lands.
  const late = h.fresh();
  recordPredictedWrite(rootOf(late), REL, join(late, REL), { content: 'export const a = 2;\n' }, writerId(SID, 'agB'), Date.now() - 3 * MINUTE_MS);
  recordToolWrite(rootOf(late), REL, hashOf('export const a = 2;\n'), Date.now() - 2 * MINUTE_MS, writerId(SID, 'agB'));
  const base = { session_id: SID, agent_id: 'agA', tool_use_id: 'late', tool_input: { command: READ_ONLY } };
  h.spawnHook('hand-write-detect.mjs', { ...base, hook_event_name: 'PreToolUse' }, late);
  save(late, EDITED);
  const post = h.spawnHookAsync('hand-write-detect.mjs', { ...base, hook_event_name: 'PostToolUse', tool_response: {} }, late);
  const lateRoot = rootOf(late);
  const giveUp = Date.now() + MINUTE_MS;
  while (!handWrites(lateRoot, SID).has(REL) && Date.now() < giveUp) await sleep(50);
  record(late);
  const lateRun = await post;
  ok('a record that lands after the call first saw the file still clears it, in the notice', lateRun.status === 0 && !lateRun.stderr.includes('HAND WRITE'));
  ok('and the file commits', !handWrites(lateRoot, SID).has(REL) && passes(late));

  const flaggedFile = h.fresh();
  save(flaggedFile, EDITED, 2 * MINUTE_MS);
  addHandWrites(rootOf(flaggedFile), SID, [REL], Date.now(), 'call-A');
  record(flaggedFile, MINUTE_MS);
  ok('a flagged file whose last save is a recorded Edit commits', passes(flaggedFile));

  const running = h.fresh();
  h.spawnHook('hand-write-detect.mjs', { session_id: SID, tool_use_id: 'open', hook_event_name: 'PreToolUse', tool_input: { command: READ_ONLY } }, running);
  save(running, EDITED);
  record(running);
  ok('a file another writer saved while a call still runs commits', passes(running));

  const rewritten = h.fresh();
  save(rewritten, EDITED, 2 * MINUTE_MS);
  record(rewritten, MINUTE_MS);
  save(rewritten, EDITED);
  addHandWrites(rootOf(rewritten), SID, [REL], Date.now(), 'call-A');
  ok('control: the same bytes saved again after the record stay held', !passes(rewritten));

  // The recorder hashes the file as it finds it: content the writer's own pre-write did not predict is not its save.
  const contradicted = h.fresh();
  recordPredictedWrite(rootOf(contradicted), REL, join(contradicted, REL), { content: EDITED }, writerId(SID, 'agB'), Date.now() - 3 * MINUTE_MS);
  save(contradicted, 'export const a = 5;\n', 2 * MINUTE_MS);
  record(contradicted, MINUTE_MS);
  addHandWrites(rootOf(contradicted), SID, [REL], Date.now(), 'call-A');
  ok('control: a record holding other content than its writer\'s prediction clears nothing', !passes(contradicted));

  // With no prediction at all, only the recorder can tell: it has the tool's input.
  const recorder = (d, toolInput) => h.spawnHook('tool-write-record.mjs', {
    session_id: SID, agent_id: 'agB', hook_event_name: 'PostToolUse', tool_name: 'Edit',
    tool_input: { file_path: join(d, REL), ...toolInput }, tool_response: {},
  }, d);
  const overwritten = h.fresh();
  save(overwritten, 'export const a = 5;\n');
  recorder(overwritten, { old_string: 'a = 1', new_string: 'a = 7' });
  addHandWrites(rootOf(overwritten), SID, [REL], Date.now(), 'call-A');
  ok('control: a record of a file that no longer holds the Edit\'s text clears nothing', !passes(overwritten));

  const intact = h.fresh();
  save(intact, EDITED);
  recorder(intact, { old_string: 'a = 1', new_string: 'a = 7' });
  addHandWrites(rootOf(intact), SID, [REL], Date.now(), 'call-A');
  ok('a record of a file that holds the Edit\'s text clears it', passes(intact));

  // The record lands inside the call's window, before the call is judged.
  const raced = h.fresh();
  const racedRun = readerCall(raced, () => {
    recordPredictedWrite(rootOf(raced), REL, join(raced, REL), { old_string: 'a = 1', new_string: 'a = 7' }, writerId(SID, 'agB'));
    save(raced, 'export const a = 5;\n');
    recorder(raced, { old_string: 'a = 1', new_string: 'a = 7' });
  });
  ok('control: a record that disagrees with both the Edit\'s text and its prediction excuses no call', racedRun.stderr.includes('HAND WRITE'));

  const changed = h.fresh();
  save(changed, EDITED, 2 * MINUTE_MS);
  record(changed, MINUTE_MS);
  save(changed, 'export const a = 99;\n', 2 * MINUTE_MS);
  addHandWrites(rootOf(changed), SID, [REL], Date.now(), 'call-A');
  ok('control: content unlike the recorded save stays held, whatever its time', !passes(changed));
} finally {
  cleanup();
}

done();
