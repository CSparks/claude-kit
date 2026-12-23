#!/usr/bin/env node
// subagent-guide-size.test.mjs — KIT-T2190: the SubagentStart context must reach a subagent whole. The harness saves a longer
// one to a file and shows a 2 KB preview, so a line added past the ceiling is never read.
// Run: node hooks/subagent-guide-size.test.mjs

import { adopted, cleanup, hook, reporter } from './test-harness.mjs';
import { BLOCKS_HIT_RULE } from './lib/blocks-hit.mjs';

// The largest SubagentStart context measured as delivered whole (numbers on KIT-T2190), less headroom.
const LARGEST_SEEN_WHOLE = 9823;
const HEADROOM = 500;
const CEILING = LARGEST_SEEN_WHOLE - HEADROOM;
// Ids of the length the harness gives: the writer-name line carries both.
const AGENT = { session_id: '00000000-1111-2222-3333-444444444444', agent_id: 'a1b2c3d4e5f6a7b8c' };

const { ok, done } = reporter('subagent-guide-size');

try {
  const repo = adopted(false);
  const run = hook('subagent-gate-guide.mjs', { hook_event_name: 'SubagentStart', agent_type: 'general-purpose', ...AGENT, cwd: repo }, repo);
  const added = JSON.parse(run.out).hookSpecificOutput.additionalContext;
  ok('the context is measured with the writer-name line in it', added.includes(`'${AGENT.session_id}|${AGENT.agent_id}'`));
  const size = Buffer.byteLength(added);
  ok(`the context is ${size} bytes, at most ${CEILING}`, size <= CEILING);
  const report = added.indexOf(BLOCKS_HIT_RULE);
  ok('the report line rule comes before the gate guide, so a cut loses it last', report > 0 && report < added.indexOf('REFUSED SHELL SEARCH OR READ'));
} finally {
  cleanup();
}
done();
