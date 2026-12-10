// quiet-advice (KIT-T1891, RDG-D277): in the quiet hours every Stop hold that would say "put it in a questionnaire" (prose-ask,
// open-fault-dispatch, idle-stop) says instead: decide reversible choices and record them, park the rest, keep working. The
// holds still hold; in the day their questionnaire wording is unchanged.
// Run: node hooks/quiet-advice.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { askOrQuiet } from './lib/quiet-advice.mjs';

const { ok, done } = reporter('quiet-advice');
const RUN = `${process.pid}-${Date.now()}`;
const NIGHT = '2026-12-10T02:30:00';
const NOON = '2026-12-10T12:00:00';
const QUIET = 'Quiet hours (23:00-09:00';
const DAY = ['ask him'];
const dir = tmpDir('quiet-advice-');

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const transcript = (reply, user = 'Keep going.') => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, [entry('user', user), entry('assistant', [{ type: 'text', text: reply }])].join('\n'));
  return file;
};
const stop = (gate, file, cwd, now, env = {}) => hook(gate, { hook_event_name: 'Stop', session_id: `s${RUN}-${n++}`, transcript_path: file }, cwd, { CLAUDE_KIT_NOW: now, ...env });
const quietHold = (r) => r.code === 2 && r.out.includes(QUIET) && r.out.includes('record it') && !r.out.includes('AskUserQuestion');
const dayHold = (r) => r.code === 2 && r.out.includes('AskUserQuestion') && !r.out.includes(QUIET);

try {
  const root = tmpDir('quiet-advice-root-');
  process.env.CLAUDE_KIT_NOW = NIGHT;
  ok('lib: at night the quiet line replaces the day lines', askOrQuiet(root, DAY).length === 1 && askOrQuiet(root, DAY)[0].startsWith(QUIET));
  process.env.CLAUDE_KIT_NOW = NOON;
  ok('lib: at noon the day lines stand', askOrQuiet(root, DAY) === DAY);
  const off = adopted(false);
  writeFileSync(join(off, '.ai', 'config.yml'), 'quiet_hours: off\n');
  process.env.CLAUDE_KIT_NOW = NIGHT;
  ok('lib: quiet_hours off keeps the day lines at night', askOrQuiet(off, DAY) === DAY);

  const d = adopted(false);
  const store = tmpDir('quiet-advice-store-');
  const PROSE = 'The kerb profile is your call.';
  ok('prose-ask at night: held, quiet wording, no questionnaire', quietHold(stop('prose-ask-gate.mjs', transcript(PROSE), d, NIGHT, { CLAUDE_KIT_BUG_STORE: store })));
  ok('prose-ask at noon: held, questionnaire wording', dayHold(stop('prose-ask-gate.mjs', transcript(PROSE), d, NOON, { CLAUDE_KIT_BUG_STORE: store })));
  const FAULT = 'The start-up freeze is still open and the curb gap is not fixed.';
  ok('open-fault at night: held, quiet wording, no questionnaire', quietHold(stop('open-fault-dispatch.mjs', transcript(FAULT), d, NIGHT)));
  ok('open-fault at noon: held, questionnaire wording', dayHold(stop('open-fault-dispatch.mjs', transcript(FAULT), d, NOON)));

  const loop = adopted(false);
  mkdirSync(join(loop, '.ai', 'decisions'), { recursive: true });
  writeFileSync(join(loop, '.ai', 'config.yml'), 'loop_rulings: [RDG-D024]\n');
  writeFileSync(join(loop, '.ai', 'decisions', 'RDG-D024-loop.md'), '---\nid: RDG-D024\ntitle: The loop runs\n---\n');
  const night = stop('idle-stop-gate.mjs', transcript('Round three landed.'), loop, NIGHT);
  ok('idle-stop at night: held, quiet wording, no questionnaire', night.code === 2 && night.out.includes(QUIET) && !/questionnaire while/.test(night.out));
  ok('idle-stop at noon: held, questionnaire wording', /questionnaire while/.test(stop('idle-stop-gate.mjs', transcript('Round three landed.'), loop, NOON).out));
} finally {
  cleanup();
}

done();
