// quiet-hours-gate (KIT-T1889, RDG-D277): between quiet_hours (default 23:00 to 09:00 local time) a questionnaire is refused
// with the reason; the emergency tag passes unless quiet_hours_emergency is false; the window comes from config.
// Run: node hooks/quiet-hours-gate.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { TRIAGE_LINE } from './lib/block-triage.mjs';
import { QUESTION_GATES } from './lib/question-gates-run.mjs';
import { QUIET_REASON, inQuietHours, quietHours } from './lib/stop-rules-config.mjs';

const { ok, done } = reporter('quiet-hours-gate');
const GATE = 'quiet-hours-gate.mjs';
const NIGHT = '2026-12-10T02:30:00';
const LATE = '2026-12-10T23:00:00';
const MORNING = '2026-12-10T09:00:00';
const NOON = '2026-12-10T12:00:00';
const EVENING = '2026-12-10T22:59:00';
const at = (iso) => new Date(iso);

const project = (config = '') => {
  const d = adopted(false);
  if (config) writeFileSync(join(d, '.ai', 'config.yml'), config);
  return d;
};
const ask = (cwd, now, question = 'Which kerb profile should the junctions use, for example the rolled one?') =>
  hook(GATE, { hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', cwd, tool_input: { questions: [{ question, options: [] }] } }, cwd, { CLAUDE_KIT_NOW: now });

try {
  const def = quietHours(tmpDir('quiet-none-'));
  ok('window: the default is 23:00 to 09:00', def.label === '23:00-09:00');
  ok('window: 02:30 and 23:00 are inside, 09:00, 12:00 and 22:59 outside', inQuietHours(def, at(NIGHT)) && inQuietHours(def, at(LATE))
    && !inQuietHours(def, at(MORNING)) && !inQuietHours(def, at(NOON)) && !inQuietHours(def, at(EVENING)));
  ok('window: a daytime window from config', (() => { const h = quietHours(project('quiet_hours: "12:00-13:00"\n')); return inQuietHours(h, at(NOON)) && !inQuietHours(h, at(NIGHT)); })());
  ok('window: off turns it off', quietHours(project('quiet_hours: off\n')) === null);
  ok('window: a malformed value keeps the default', quietHours(project('quiet_hours: late\n')).label === '23:00-09:00');

  const d = project();
  const night = ask(d, NIGHT);
  ok('gate: a questionnaire at 02:30 is refused with the reason', night.code === 2 && night.out.includes(QUIET_REASON));
  ok('gate: the refusal names the emergency tag, the check id and the triage line', night.out.includes('[emergency:') && night.out.includes('id: quiet-hours') && night.out.includes(TRIAGE_LINE));
  ok('gate: a questionnaire at noon passes', ask(d, NOON).code === 0);
  ok('gate: at 09:00 the window has closed', ask(d, MORNING).code === 0);
  ok('gate: the emergency tag passes at night', ask(d, NIGHT, 'The deploy key leaked; revoke it now? [emergency: a leaked credential only Chris can revoke]').code === 0);
  ok('gate: with quiet_hours_emergency false the tag does not pass', ask(project('quiet_hours_emergency: false\n'), NIGHT, 'Revoke it? [emergency: leaked key]').code === 2);
  ok('gate: quiet_hours off passes at night', ask(project('quiet_hours: off\n'), NIGHT).code === 0);
  ok('gate: an unadopted folder passes', ask(tmpDir('quiet-bare-'), NIGHT).code === 0);
  ok('wiring: judged with every questionnaire gate', QUESTION_GATES.includes(GATE));
} finally {
  cleanup();
}

done();
