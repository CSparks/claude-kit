// prose-ask narrowing (KIT-T1894): a wait phrase inside a relative clause ("anything that needs your decision",
// "which is your call") and a conditional "If ..., tell me and I'll ..." report are not asks; a direct ask still blocks, and
// the gate reads narration blocks of the turn never. Run: node hooks/prose-ask-narrowing.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { proseAskMatches } from './lib/prose-ask.mjs';

const { ok, done } = reporter('prose-ask-narrowing');
const GATE = 'prose-ask-gate.mjs';
const RUN = `${process.pid}-${Date.now()}`;
const dir = tmpDir('prose-ask-narrowing-');

const PASSES = [
  'Anything that needs your decision goes in the next bill.',
  'Qwen4 at 512K fits one agent at 26.9 GB, but concurrency gains are unmeasured and would need a load test, which is your call.',
  'The rest is a list of steps that need your approval in the next bill.',
  'If it still says 18%, tell me and I\'ll check how Task Manager counts.',
  'If the Performance tab still says 18% while all cores are pegged, tell me and I\'ll check how Task Manager is counting.',
];
const BLOCKS = [
  'This needs your decision.',
  'I\'m waiting on your answers before I scope X.',
  'Your call.',
  'The lane is wired. Your call.',
  'Tell me which lane to wire.',
  'If you want the lane wired, tell me and I\'ll do it.',
  'It needs your approval before I commit.',
];

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const signature = Buffer.concat([Buffer.from([8, 4, 18, 32]), Buffer.from('B\tnarration'), Buffer.from('payload')]).toString('base64');
const transcript = (lines) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, lines.join('\n'));
  return file;
};

try {
  for (const sentence of PASSES) ok(`passes: ${sentence}`, proseAskMatches(sentence).length === 0, JSON.stringify(proseAskMatches(sentence)));
  for (const sentence of BLOCKS) ok(`blocks: ${sentence}`, proseAskMatches(sentence).length > 0);

  const d = adopted(false);
  const stop = (lines, session) => hook(GATE, { hook_event_name: 'Stop', session_id: session, transcript_path: transcript(lines), last_assistant_message: 'Done.' }, d);
  const narrated = [entry('user', 'Carry on.'), entry('assistant', [{ type: 'thinking', thinking: 'This is your call.', signature }]), entry('assistant', [{ type: 'text', text: 'Done.' }])];
  ok('a narration block holding a hard phrase is not read', stop(narrated, `narr-${RUN}`).code === 0);
  const texted = [entry('user', 'Carry on.'), entry('assistant', [{ type: 'text', text: 'Still waiting on you for the go-ahead.' }]), entry('assistant', [{ type: 'text', text: 'Done.' }])];
  ok('control: an earlier text block with a hard phrase still blocks', stop(texted, `text-${RUN}`).code === 2);
} finally {
  cleanup();
}

done();
