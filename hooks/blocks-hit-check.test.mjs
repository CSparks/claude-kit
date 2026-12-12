// blocks-hit-check (KIT-T1884): a subagent whose transcript shows a kit hook block is held once at its stop until its report
// carries a `Blocks hit:` line; the report is the last SubagentHandback message or the last text; every subagent is told the
// rule at start. Run: node hooks/blocks-hit-check.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ENV, adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { BLOCKS_HIT_RULE, agentReport, kitBlocks, namesBlocks } from './lib/blocks-hit.mjs';
import { readEvents } from './lib/gate-strictness.mjs';
import { isRider, ridersFor } from './lib/riders.mjs';

const { ok, done } = reporter('blocks-hit-check');
const dir = tmpDir('blocks-hit-');
const REFUSAL = 'PreToolUse:Bash hook error: [node "kit/hooks/compat-run.mjs" query-gate.mjs]: \nBLOCKED: a line-range read of a named file with a shell text tool (Read shows any line range of it).\n  head -60\nTo exclude from this check (id: one-file-search) — add ONE:';
let n = 0;
const row = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const transcript = (rows) => { const f = join(dir, `a${n++}.jsonl`); writeFileSync(f, rows.join('\n')); return f; };
const blockedRun = (finish) => transcript([
  row('user', 'Plan the sign port.'),
  row('assistant', [{ type: 'tool_use', id: 't1', name: 'Bash', input: { command: 'cat -n error.rs | head -60' } }]),
  row('user', [{ type: 'tool_result', tool_use_id: 't1', content: REFUSAL, is_error: true }]),
  row('assistant', [{ type: 'tool_use', id: 't2', name: 'Read', input: { file_path: 'error.rs' } }]),
  row('user', [{ type: 'tool_result', tool_use_id: 't2', content: 'fn main() {}' }]),
  ...finish,
]);
const handback = (message) => row('assistant', [{ type: 'tool_use', id: 'h1', name: 'SubagentHandback', input: { message } }]);
const text = (t) => row('assistant', [{ type: 'text', text: t }]);

try {
  const d = adopted(false);
  const stop = (file, extra = {}) => hook('blocks-hit-check.mjs', { hook_event_name: 'SubagentStop', agent_id: 'a1', agent_transcript_path: file, ...extra }, d);

  ok('the check rides the SubagentStop carrier every open session runs', isRider('blocks-hit-check.mjs') && ridersFor('SubagentStop', 'agent-roster.mjs').some((r) => r.script === 'blocks-hit-check.mjs'));
  const silent = blockedRun([handback('The plan: three landings.')]);
  ok('the transcript reader finds the block and its check id', kitBlocks(silent).length === 1 && kitBlocks(silent)[0].check === 'one-file-search');
  ok('the report is the hand-back message', agentReport(silent) === 'The plan: three landings.');

  const held = stop(silent);
  ok('a hand-back without the line, after a block, is held', held.code === 2 && /Blocks hit:/.test(held.out) && /one-file-search/.test(held.out), held.out);
  ok('control: a second stop of the same agent passes (stop_hook_active)', stop(silent, { stop_hook_active: true }).code === 0);
  ok('a hand-back naming the block passes', stop(blockedRun([handback('The plan.\nBlocks hit: one-file-search (process failure): used Read instead.')])).code === 0);
  process.env.CLAUDE_HOME = ENV.CLAUDE_HOME;
  const calledStrict = stop(blockedRun([handback('The plan.\nBlocks hit: one-file-search (gate too strict): the read was reasonable.')]));
  ok('a hand-back calling the block too strict passes and records the verdict (KIT-D190)', calledStrict.code === 0 && readEvents().some((e) => e.kind === 'verdict' && e.check === 'one-file-search' && e.stopped));
  const first = handback('The plan.');
  const second = handback('The plan.\nBlocks hit: one-file-search (process failure): used Read instead.');
  const dupRefused = row('user', [{ type: 'tool_result', tool_use_id: 'h1', content: 'SubagentHandback refused: a report was already delivered', is_error: true }]);
  ok('a second hand-back refused as a duplicate still names the blocks (KIT-T1921)', stop(blockedRun([first, dupRefused, second, dupRefused])).code === 0);
  ok('a plain text after a hand-back that carried the line does not hide it', stop(blockedRun([second, text('Delivered.')])).code === 0);
  ok('control: no report carries the line, still held', stop(blockedRun([first, dupRefused, text('Delivered.')])).code === 2);
  ok('a final text report with the line passes', stop(blockedRun([text('The plan.\n- **Blocks hit:** one-file-search, process failure.')])).code === 0);
  ok('a final text report without the line is held', stop(blockedRun([text('The plan.')])).code === 2);
  ok('control: a run with no block needs no line', stop(transcript([row('user', 'x'), handback('Done.')])).code === 0);
  ok('control: an ordinary tool error is no kit block', kitBlocks(transcript([row('user', [{ type: 'tool_result', tool_use_id: 'x', content: 'Exit code 1\nerror: pathspec', is_error: true }])])).length === 0);
  ok('the line is read wherever the report puts it', namesBlocks('Report.\n5. Blocks hit: none') && !namesBlocks('no blocks were hit'));

  const start = hook('subagent-gate-guide.mjs', { hook_event_name: 'SubagentStart', cwd: d }, d);
  ok('every subagent is told the rule at start', start.out.includes(BLOCKS_HIT_RULE.slice(0, 60)));
} finally {
  cleanup();
}
done();
