// idle-stop-gate (KIT-T1889, RDG-D276, RDG-D277): a Stop with a loop ruling in force, no live agent and no wakeup in the turn
// is held once with the dispatch-or-wakeup instruction; his "stop" passes, "don't stop" does not.
// Run: node hooks/idle-stop-gate.test.mjs

import { cpSync, mkdirSync, utimesSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from '../test-harness.mjs';
import { TRIAGE_LINE } from '../lib/block-triage.mjs';
import { openLoops, toldToStop } from './lib/open-work.mjs';
import { ridersFor } from './lib/riders.mjs';

const { ok, done } = reporter('idle-stop-gate');
const GATE = 'idle-stop-gate.mjs';
const RUN = `${process.pid}-${Date.now()}`;
const dir = tmpDir('idle-stop-');
const MINUTE_MS = 60 * 1000;
const LIVE_AGE_MS = 5 * MINUTE_MS;
const DEAD_PID = 2 ** 22 - 1;
const LOOP = 'RDG-D024';
const AMENDED = `AMENDED (one part) BY RDG-D276 (Never stop working): that part is replaced by RDG-D276; the rest of this decision stands\n---\nid: ${LOOP}\ntitle: The loop runs until Chris says stop\n---\n`;

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const call = (id, name) => [entry('assistant', [{ type: 'tool_use', id, name, input: {} }]), entry('user', [{ type: 'tool_result', tool_use_id: id, content: 'ok' }])];
const transcript = ({ user = 'Keep going.', calls = [] } = {}) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, [entry('user', user), ...calls.flat(), entry('assistant', [{ type: 'text', text: 'Round three landed.' }])].join('\n'));
  return file;
};
const project = ({ config = `loop_rulings: [${LOOP}]\n`, decisions = { [`${LOOP}-the-loop.md`]: AMENDED }, roster = [] } = {}) => {
  const d = adopted(false);
  mkdirSync(join(d, '.ai', 'decisions'), { recursive: true });
  writeFileSync(join(d, '.ai', 'config.yml'), config);
  for (const [name, text] of Object.entries(decisions)) writeFileSync(join(d, '.ai', 'decisions', name), text);
  if (roster.length) writeFileSync(join(d, '.ai', 'agents.jsonl'), `${roster.join('\n')}\n`);
  return d;
};
const liveRow = () => JSON.stringify({ ts: new Date(Date.now() - LIVE_AGE_MS).toISOString(), id: 'alive0001', status: 'in-flight', scope: 'x:fix' });

try {
  ok('loops: a ruling with an amended part stays in force', openLoops(project()).join() === LOOP);
  ok('loops: no loop_rulings key, nothing open', openLoops(project({ config: '' })).length === 0);
  ok('loops: a listed ruling with no decision file is not open', openLoops(project({ decisions: {} })).length === 0);
  ok('loops: a ruling superseded whole is not open', openLoops(project({ decisions: {
    [`${LOOP}-the-loop.md`]: AMENDED,
    'RDG-D999-ends.md': `---\nid: RDG-D999\ntitle: The loop ends\nsupersedes: ${LOOP}\n---\n`,
  } })).length === 0);
  ok('stop words: "stop" passes', toldToStop('Stop.') && toldToStop('ok, stop the loop') && toldToStop('You can stop now.'));
  ok('stop words: "don\'t stop now" does not', !toldToStop("Don't stop now.") && !toldToStop('Never stop the loop.') && !toldToStop('do not pause'));
  ok('stop words: a question about stopping does not', !toldToStop('So why did you stop working overnight?') && !toldToStop('Why did you stop now?'));
  ok('stop words: "good night" and "that\'s all" do not', !toldToStop('Good night.') && !toldToStop("That's all for today."));

  let s = 0;
  const slots = tmpDir('idle-stop-slots-');
  const stop = (file, cwd, extra = {}, env = { CLAUDE_KIT_BUILD_SLOT_DIR: slots }) => hook(GATE, { hook_event_name: 'Stop', session_id: `s${RUN}-${s++}`, transcript_path: file, ...extra }, cwd, env);
  const d = project();
  const held = stop(transcript(), d);
  ok('gate: a loop in force with nothing running is held', held.code === 2 && held.out.includes(LOOP) && held.out.includes('schedule a wakeup'));
  ok('gate: the hold carries the check id and the triage line', held.out.includes('id: idle-stop') && held.out.includes(TRIAGE_LINE));
  ok('gate: a foreground agent that already returned leaves it idle', stop(transcript({ calls: [call('toolu_A', 'Agent')] }), d).code === 2);
  ok('gate: a live roster row passes', stop(transcript(), project({ roster: [liveRow()] })).code === 0);
  ok('gate: a wakeup scheduled in the turn passes', stop(transcript({ calls: [call('toolu_W', 'ScheduleWakeup')] }), d).code === 0);
  ok('gate: his "stop" passes', stop(transcript({ user: 'Stop the loop.' }), d).code === 0);
  ok('gate: his "don\'t stop" is held', stop(transcript({ user: "Don't stop working tonight." }), d).code === 2);
  ok('gate: his "good night" is held', stop(transcript({ user: 'Good night.' }), d).code === 2);
  ok('gate: no loop ruling, no hold', stop(transcript(), project({ config: '' })).code === 0);
  ok('gate: stop_hook_active passes', stop(transcript(), d, { stop_hook_active: true }).code === 0);
  ok('gate: a subagent passes', stop(transcript(), d, { agent_id: 'a1b2c3d4e5f6a7b8c' }).code === 0);
  ok('gate: a payload with no transcript passes', hook(GATE, { hook_event_name: 'Stop', session_id: `s${RUN}-none` }, d).code === 0);
  const withSubmodule = (rows = []) => {
    const top = project();
    const sub = adopted(false);
    writeFileSync(join(top, '.gitmodules'), `[submodule "sub"]\n\tpath = sub\n\turl = ${sub}\n`);
    cpSync(sub, join(top, 'sub'), { recursive: true });
    if (rows.length) writeFileSync(join(top, 'sub', '.ai', 'agents.jsonl'), `${rows.join('\n')}\n`);
    return top;
  };
  ok('gate: a live row in a submodule roster passes (a dispatch hook that ran in the submodule wrote it)', stop(transcript(), withSubmodule([liveRow()])).code === 0);
  ok('gate: a finished row in a submodule roster is still held', stop(transcript(), withSubmodule([JSON.stringify({ ts: new Date().toISOString(), id: 'alive0001', status: 'done' })])).code === 2);
  ok('gate: a submodule with no live row is held', stop(transcript(), withSubmodule()).code === 2);

  const ticket = (dir, name, rec) => {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, name), JSON.stringify({ pid: process.pid, host: hostname(), label: 'cargo check', jobs: 1, ts: new Date().toISOString(), ...rec }));
  };
  const slotsFor = () => tmpDir('idle-stop-slots-');
  const withSlots = (dir) => ({ CLAUDE_KIT_BUILD_SLOT_DIR: dir });
  const queuedBuild = slotsFor();
  mkdirSync(join(d, 'rust'));
  ticket(join(queuedBuild, 'queue'), '001-1-aaaaaa', { cwd: join(d, 'rust') });
  ok('gate: a queued cargo check in the repo passes', stop(transcript(), d, {}, withSlots(queuedBuild)).code === 0);
  const runningBuild = slotsFor();
  ticket(runningBuild, 'slot-001-1-bbbbbb', { cwd: d });
  ok('gate: a running cargo build in the repo passes', stop(transcript(), d, {}, withSlots(runningBuild)).code === 0);
  const otherRepo = slotsFor();
  ticket(join(otherRepo, 'queue'), '001-1-cccccc', { cwd: join(tmpDir('idle-stop-other-'), 'rust') });
  ok('gate: a queued build of another checkout is held', stop(transcript(), d, {}, withSlots(otherRepo)).code === 2);
  const deadBuild = slotsFor();
  ticket(join(deadBuild, 'queue'), '001-1-dddddd', { cwd: d, pid: DEAD_PID });
  ok('gate: a queued build whose process is gone is held', stop(transcript(), d, {}, withSlots(deadBuild)).code === 2);

  const job = (tree, id, rec = {}, result = false) => {
    mkdirSync(join(tree, 'target', 'broker', 'queue'), { recursive: true });
    writeFileSync(join(tree, 'target', 'broker', 'queue', `${id}.json`), JSON.stringify({ id, ...rec }));
    if (result) {
      mkdirSync(join(tree, 'target', 'broker', 'results'), { recursive: true });
      writeFileSync(join(tree, 'target', 'broker', 'results', `${id}.json`), '{}');
    }
    return tree;
  };
  ok('gate: a queued broker job passes', stop(transcript(), job(project(), 'j-1')).code === 0);
  ok('gate: a broker job with a final result is held', stop(transcript(), job(project(), 'j-2', {}, true)).code === 2);
  ok('gate: a queued measurement job is held', stop(transcript(), job(project(), 'j-3', { measure: true })).code === 2);

  // KIT-T1943: an agent a SendMessage resumed is live until it stops; the roster keeps its row terminal and stamps resumedAt.
  const claudeHome = tmpDir('idle-stop-home-');
  const withHome = { CLAUDE_KIT_BUILD_SLOT_DIR: slots, CLAUDE_HOME: claudeHome };
  const agentTranscript = (id, idleMs) => {
    const sub = join(claudeHome, 'projects', 'p', 'sess', 'subagents');
    mkdirSync(sub, { recursive: true });
    const file = join(sub, `agent-${id}.jsonl`);
    writeFileSync(file, `${entry('user', 'continue')}\n`);
    const at = (Date.now() - idleMs) / 1000;
    utimesSync(file, at, at);
  };
  const ago = (minutes) => new Date(Date.now() - minutes * MINUTE_MS).toISOString();
  const rosterOf = (id, ...rows) => project({ roster: rows.map(([minutes, rec]) => JSON.stringify({ ts: ago(minutes), id, ...rec })) });
  const DISPATCHED = [30, { status: 'in-flight', scope: 'x:fix', model: 'sonnet' }];
  const ENDED = [20, { status: 'done' }];
  const RESUMED = [5, { resumed: true, model: 'sonnet', source: 'sendmessage' }];
  agentTranscript('resumed001', MINUTE_MS);
  ok('KIT-T1943: an agent resumed by SendMessage after its last end, its transcript fresh, is live: no hold', stop(transcript(), rosterOf('resumed001', DISPATCHED, ENDED, RESUMED), {}, withHome).code === 0);
  ok('KIT-T1943: no agent at all with a loop open is still held', stop(transcript(), d, {}, withHome).code === 2);
  ok('KIT-T1943: an agent that ended and was never resumed is held though its transcript is fresh', stop(transcript(), rosterOf('resumed001', DISPATCHED, ENDED), {}, withHome).code === 2);
  ok('KIT-T1943: a resumed agent that ended again is held', stop(transcript(), rosterOf('resumed001', DISPATCHED, ENDED, [10, { resumed: true, model: 'sonnet', source: 'sendmessage' }], [2, { status: 'done' }]), {}, withHome).code === 2);
  agentTranscript('resumed002', 3 * 60 * MINUTE_MS);
  ok('KIT-T1943: a resumed agent whose transcript went quiet for hours is held', stop(transcript(), rosterOf('resumed002', DISPATCHED, ENDED, RESUMED), {}, withHome).code === 2);

  ok('wiring: rides after flush.mjs on Stop', ridersFor('Stop', 'flush.mjs').some((r) => r.script === GATE));
} finally {
  cleanup();
}

done();
