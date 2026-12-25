// hand-write-detect when git puts back a file's latest Edit or Write content during a shell call (KIT-T1736, KIT-T1737):
// another writer's stash pop of its own Edit, landing while a read-only call of a sibling agent runs, is no hand write of
// that call, so the shared session ledger never flags the file and the owner's commit passes. Content git never stored,
// content unlike the latest Edit and an older Edit's content are still hand writes.
// Run: node hooks/hand-write-last-tool-write.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, git, reporter } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-last-tool-write');

const EDITED = 'export const a = 7;\n';
const LATER_EDIT = 'export const a = 8;\n';
const NOVEL = 'export const a = 99;\n';
const REL = 'src/a.mjs';
const SID = 'S';
const OWNER_AGENT = 'agB';
const READER_AGENT = 'agA';
const READ_ONLY = 'node -e "console.log(1)"';
const MINUTE_MS = 60 * 1000;

try {
  const h = handWriteHarness();
  process.env.CLAUDE_KIT_TURN_STATE = h.state;
  const { recordToolWrite, writerId } = await import('../lib/tool-writes.mjs');
  const { contentHashOf } = await import('../lib/shell-snapshot.mjs');

  const flagged = (r) => r.status === 2 && r.stderr.includes(REL);
  const clean = (r) => r.status === 0 && !r.stderr.includes('HAND WRITE');

  // The repo root as the hooks name it (git's spelling, not the temp dir's short form): the turn-state key.
  const rootOf = (d) => git(['rev-parse', '--show-toplevel'], d).trim();
  // An Edit of `text` by the owner agent, confirmed `agoMs` ago, as the PostToolUse recorder leaves it.
  const ownerEdit = (d, text, agoMs) => {
    writeFileSync(join(d, REL), text);
    recordToolWrite(rootOf(d), REL, contentHashOf(d, REL), Date.now() - agoMs, writerId(SID, OWNER_AGENT));
  };
  // One shell call of the reader agent: Pre, the action, Post.
  let id = 0;
  const readerCall = (d, command, action) => {
    const base = { session_id: SID, agent_id: READER_AGENT, tool_use_id: `c${++id}`, tool_input: { command } };
    h.spawnHook('hand-write-detect.mjs', { ...base, hook_event_name: 'PreToolUse' }, d);
    action();
    return h.spawnHook('hand-write-detect.mjs', { ...base, hook_event_name: 'PostToolUse', tool_response: {} }, d);
  };

  const popped = h.fresh();
  ownerEdit(popped, EDITED, MINUTE_MS);
  git(['stash', 'push', '--', REL], popped);
  const popRun = readerCall(popped, READ_ONLY, () => git(['stash', 'pop'], popped));
  ok('KIT-T1736: another writer\'s stash pop of its own Edit during a read-only call is not that call\'s hand write', clean(popRun));
  ok('KIT-T1737: so the owner\'s commit of the file passes (the session ledger holds no flag for it)', h.commit(popped, SID, [REL]).code === 0);

  const neverStored = h.fresh();
  ownerEdit(neverStored, EDITED, MINUTE_MS);
  writeFileSync(join(neverStored, REL), NOVEL);
  const replayRun = readerCall(neverStored, READ_ONLY, () => writeFileSync(join(neverStored, REL), EDITED));
  ok('control: the last Edit\'s content written back by hand, a blob git never stored, is still a hand write', flagged(replayRun));

  const novel = h.fresh();
  ownerEdit(novel, EDITED, MINUTE_MS);
  const novelRun = readerCall(novel, READ_ONLY, () => writeFileSync(join(novel, REL), NOVEL));
  ok('control: content unlike the last Edit is still a hand write', flagged(novelRun));
  ok('control: and its commit is still refused', h.commit(novel, SID, [REL]).code === 2);

  const older = h.fresh();
  ownerEdit(older, EDITED, 2 * MINUTE_MS);
  git(['stash', 'push', '--', REL], older);
  git(['stash', 'apply'], older);
  ownerEdit(older, LATER_EDIT, MINUTE_MS);
  const olderRun = readerCall(older, READ_ONLY, () => writeFileSync(join(older, REL), EDITED));
  ok('control: an older Edit\'s content put back, even one git stored, is still a hand write', flagged(olderRun));
} finally {
  cleanup();
}

done();
