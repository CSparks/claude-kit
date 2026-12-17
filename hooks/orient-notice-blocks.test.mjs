// orient's one-line notices each start a block of their own (KIT-T2058): the UAT handoff line, the publish follow-up,
// the models line and the broker lines; the q gates line sits in the retrieval block, which is never cut. A line with no block header is read by the fitter as part of the
// block above it and is cut with that block, so an over-budget start would lose it.
// Run: node hooks/orient-notice-blocks.test.mjs

import { join } from 'node:path';
import { RULES_APART_ENV } from './lib/rule-block.mjs';
import { fitOrientation } from './lib/orient-budget.mjs';
import { noteActivity, recordHandoff } from './lib/uat-day.mjs';
import { finishFollowup, recordFollowup } from '../scripts/publish-followup.mjs';
import { processOnce } from '../scripts/broker/queue.mjs';
import { writeJob } from '../scripts/broker/result.mjs';
import { buildPatchJob } from '../scripts/broker/submit-lib.mjs';
import { envelope, fixture } from '../scripts/broker/patchkit.mjs';
import { cleanup, fixtureKit, hook, isoDaysAgo, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('orient-notice-blocks');
const HOUR = 3600000;
const MINUTE = 60000;
const HANDOFF_HOURS_AGO = 60;
const WORK_FROM_HOURS_AGO = 40;
const WORK_TO_HOURS_AGO = 10;
const BEAT_MINUTES = 20;
const BLOCK_START = /^(--- |!! |=== )/;
// The smallest budget: every block the fitter may shorten is cut to its header, so only whole blocks it never cuts remain.
const NO_ROOM = 1;

const NOTICES = {
  'the overdue UAT handoff line': /UAT HANDOFF OVERDUE/,
  'the publish follow-up line': /PUBLISH FOLLOW-UP passed/,
  'the models line': /models: oldest row evidence/,
  'the broker status line': /broker: daemon (not running|live)/,
};

const s = fixture();
try {
  const state = tmpDir('notice-turn-');
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const runtime = tmpDir('notice-runtime-');
  const now = Date.now();
  recordHandoff(s.root, { run: 'the game', doWhat: 'press start' }, new Date(now - HANDOFF_HOURS_AGO * HOUR));
  for (let t = now - WORK_FROM_HOURS_AGO * HOUR; t <= now - WORK_TO_HOURS_AGO * HOUR; t += BEAT_MINUTES * MINUTE) noteActivity(s.root, t);
  recordFollowup(runtime, { sha: 'abc1234', files: ['scripts/a.test.mjs'], pid: 1 });
  finishFollowup(runtime, { failed: [] });
  const { job } = buildPatchJob(s.cfg, { ticket: 'T-7', land: true, title: 'x' }, envelope(['beta', 'BETA']));
  writeJob(s.cfg, job);
  processOnce(s.cfg);

  const out = hook('orient.mjs', {}, s.root, {
    [RULES_APART_ENV]: '1',
    CLAUDE_KIT_TURN_STATE: state,
    CLAUDE_KIT_RUNTIME: runtime,
    CLAUDE_KIT_LADDER_ROOT: fixtureKit(isoDaysAgo(0)),
    CLAUDE_KIT_BUG_STORE: join(tmpDir('notice-no-kit-'), 'none'),
    CLAUDE_KIT_DATA_SYNC_HOME: tmpDir('notice-no-sync-'),
  }).out;
  const lines = out.split('\n');
  const fitted = fitOrientation(out, { budget: NO_ROOM }).text;
  for (const [name, pattern] of Object.entries(NOTICES)) {
    const line = lines.find((l) => pattern.test(l));
    ok(`orient KIT-T2058: ${name} is printed`, Boolean(line));
    ok(`orient KIT-T2058: ${name} starts a block of its own`, Boolean(line) && BLOCK_START.test(line));
    ok(`orient KIT-T2058: ${name} survives an over-budget start`, pattern.test(fitted));
  }
  ok('orient KIT-T2058: the q gates line sits in the retrieval block and survives an over-budget start', /q gates agent\|plan\|question\|source/.test(fitted));
} finally {
  s.done();
  cleanup();
}

done();
