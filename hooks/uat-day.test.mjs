// uat-day (KIT-D184, KIT-T1785): a session never works more than one day without a UAT handoff. `t uat` records the handoff
// in .ai/uat-handoffs.jsonl; the Stop hook counts session work per project (idle gaps are not work); orient and the Stop hook
// say so past the limit, and Stop blocks once on a closing reply that does not open with how long it has been and what blocks.
// Run: node hooks/uat-day.test.mjs

import { mkdirSync, readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, project, reporter, script, tmpDir } from './test-harness.mjs';
import { gitRoot } from './lib.mjs';
import {
  IDLE_GAP_HOURS, UAT_LIMIT_HOURS, lastHandoff, noteActivity, openingOk, orientLine, readHandoffs, recordHandoff, stopCheck, uatStatus,
} from './lib/uat-day.mjs';

const { ok, done } = reporter('uat-day');
const HOUR = 3600000;
const MINUTE = 60000;
const state = tmpDir('uat-day-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;

const rootOf = (dir) => { const here = process.cwd(); process.chdir(dir); try { return gitRoot(); } finally { process.chdir(here); } };

// A working day: a beat every ten minutes from 09:00 to 18:00 local-free UTC.
function workDay(root, dayStartMs, { hours = 9, every = 10 * MINUTE } = {}) {
  for (let t = dayStartMs; t <= dayStartMs + hours * HOUR; t += every) noteActivity(root, t);
}
const DAY = 24 * HOUR;
const DEC_3 = Date.UTC(2026, 11, 3, 9, 0, 0);

try {
  // --- the record
  const repo = project('x');
  const root = rootOf(repo);
  ok('no record, no work: nothing to say', uatStatus(root, DEC_3) === null && orientLine(root, DEC_3) === '' && stopCheck(root, { reply: 'Done.', stopActive: false, nowMs: DEC_3 }) === '');
  const refused = (fn) => { try { fn(); return false; } catch { return true; } };
  ok('a handoff needs what he runs and what to do in it', refused(() => recordHandoff(root, { run: '', doWhat: 'walk in' })) && refused(() => recordHandoff(root, { run: 'cargo run', doWhat: '  ' })));
  ok('a screenshot, plan, test result or push is never a handoff', ['a screenshot of the room', 'the floor plan', 'cargo test -p x', 'test results: 12 passed', 'pushed to main'].every((run) => refused(() => recordHandoff(root, { run, doWhat: 'look at it' }))));
  ok('nothing was written by the refusals', readHandoffs(root).length === 0 && !existsSync(join(repo, '.ai', 'uat-handoffs.jsonl')));
  const first = recordHandoff(root, { run: 'cargo run -p road-generator -- --walk-in', doWhat: 'walk through the front door and read the room names' }, new Date(DEC_3));
  ok('a handoff is one line in the store record', first.at === new Date(DEC_3).toISOString() && readFileSync(join(repo, '.ai', 'uat-handoffs.jsonl'), 'utf8').trim().split('\n').length === 1 && lastHandoff(root).run.startsWith('cargo run'));

  // --- the incident: four working days on one project, no handoff after the first
  workDay(root, DEC_3);
  let s = uatStatus(root, DEC_3 + 9 * HOUR);
  ok(`after one nine-hour day the work is about 9 h and not over (${s.hours.toFixed(1)} h)`, s.hours > 8.9 && s.hours < 9.1 && !s.over);
  workDay(root, DEC_3 + DAY);
  s = uatStatus(root, DEC_3 + DAY + 9 * HOUR);
  ok(`nights are not work: two days count about 18 h, not 33 (${s.hours.toFixed(1)} h)`, s.hours > 17.8 && s.hours < 18.2 && !s.over);
  ok('past the limit nothing says so while the work is under it', orientLine(root, DEC_3 + 2 * DAY).startsWith('UAT handoff:') && !/OVERDUE/.test(orientLine(root, DEC_3 + 2 * DAY)));
  workDay(root, DEC_3 + 2 * DAY);
  s = uatStatus(root, DEC_3 + 2 * DAY + 9 * HOUR);
  ok(`the third nine-hour day passes the ${UAT_LIMIT_HOURS} h limit (${s.hours.toFixed(1)} h)`, s.over && s.hours > 26.8);
  workDay(root, DEC_3 + 3 * DAY);
  workDay(root, DEC_3 + 4 * DAY);
  s = uatStatus(root, DEC_3 + 4 * DAY + 9 * HOUR);
  ok('the incident shape (Dec 3 to Dec 7, nine hours a day) is over the limit', s.over && s.hours > 44);
  const line = orientLine(root, DEC_3 + 4 * DAY + 9 * HOUR);
  ok('orient names the overdue state, the hours, the last handoff and the command', /UAT HANDOFF OVERDUE/.test(line) && /45 h/.test(line) && /2026-12-03/.test(line) && /t uat --run/.test(line));

  // --- the Stop check
  const nowMs = DEC_3 + 4 * DAY + 9 * HOUR;
  const block = stopCheck(root, { reply: 'Landed the walls. To try: open the game.', stopActive: false, nowMs });
  ok('a closing reply that does not open with it is blocked once', /UAT handoff overdue/i.test(block) && /blocked by/.test(block) && /t uat --run/.test(block));
  ok('a second stop in the same turn is allowed (block once)', stopCheck(root, { reply: 'Landed the walls.', stopActive: true, nowMs }) === '');
  const example = /e\.g\.\s*\n\s*(.+)\n/.exec(block)?.[1] || '';
  const concrete = example.replace('<what>', 'the walk-in needs doors and stairs');
  ok(`the block's own example satisfies the check ("${example}")`, example.length > 0 && openingOk(concrete) && stopCheck(root, { reply: `${concrete}\n\nThe plan is to cut the slice to one room.`, stopActive: false, nowMs }) === '');
  ok('a natural opening with the length and the blocker passes', openingOk('UAT handoff is 2 days late: the interiors have no entry point yet, which blocks it. Cutting to one room.'));
  ok('a reply that says it only after its first paragraph does not pass', !openingOk(`${'Landed the wall fix and the test rig. '.repeat(14)}UAT handoff overdue: 45 h, blocked by doors.`));
  ok('a numberless or blocker-less opening does not pass', !openingOk('UAT handoff is overdue.') && !openingOk('It has been 45 h since the UAT handoff.'));

  // --- a handoff resets the count
  recordHandoff(root, { run: 'the game with --walk-in', doWhat: 'enter the house and open the cellar door' }, new Date(nowMs + HOUR));
  noteActivity(root, nowMs + HOUR + 5 * MINUTE);
  s = uatStatus(root, nowMs + HOUR + 5 * MINUTE);
  ok('a recorded handoff resets the work to about zero', !s.over && s.hours < 0.2 && readHandoffs(root).length === 2);
  ok('with the count reset the Stop check is quiet', stopCheck(root, { reply: 'Landed.', stopActive: false, nowMs: nowMs + HOUR + 5 * MINUTE }) === '');

  // --- no handoff ever recorded: the clock starts at the first recorded work
  const fresh = rootOf(project('y'));
  for (let h = 0; h < 30; h += 1) noteActivity(fresh, DEC_3 + h * 50 * MINUTE);
  s = uatStatus(fresh, DEC_3 + 30 * 50 * MINUTE);
  ok('with no handoff on record the work still counts and trips the limit', s && s.last === null && s.over && /none recorded/.test(orientLine(fresh, DEC_3 + 30 * 50 * MINUTE)));
  const idleOnly = rootOf(project('z'));
  noteActivity(idleOnly, DEC_3);
  noteActivity(idleOnly, DEC_3 + 2 * DAY);
  ok(`two beats ${IDLE_GAP_HOURS}+ hours apart count no work`, (uatStatus(idleOnly, DEC_3 + 2 * DAY)?.hours ?? 0) === 0);

  // --- the hooks
  const hooked = project('x');
  const hookedRoot = rootOf(hooked);
  const env = { CLAUDE_KIT_TURN_STATE: state };
  const quiet = hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'Done.' }, hooked, env);
  ok('the Stop hook is quiet in a project with no such work', quiet.code === 0 && !/UAT/.test(quiet.out));
  ok('orient is quiet in a project with no such work', !/UAT handoff: |UAT HANDOFF OVERDUE/.test(hook('orient.mjs', {}, hooked, env).out));
  const now = Date.now();
  recordHandoff(hookedRoot, { run: 'the game', doWhat: 'press start' }, new Date(now - 60 * HOUR));
  for (let t = now - 40 * HOUR; t <= now - 10 * HOUR; t += 20 * MINUTE) noteActivity(hookedRoot, t);
  const blocked = hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'Landed the fix.' }, hooked, env);
  ok('the Stop hook blocks a reply that omits it', blocked.code === 2 && /UAT handoff overdue/i.test(blocked.out));
  const again = hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'Landed the fix.', stop_hook_active: true }, hooked, env);
  ok('the Stop hook lets the second stop through', !/UAT handoff overdue/i.test(again.out));
  const opened = hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'UAT handoff overdue: 30 h of work since the last (2026-12-05); blocked by: the cellar has no door.\n\nLanded.' }, hooked, env);
  ok('the Stop hook passes a reply that opens with it', !/UAT handoff overdue/i.test(opened.out.replace(/UAT handoff overdue: 30 h/, '')));
  ok('orient shows the overdue line with the hours', /UAT HANDOFF OVERDUE/.test(hook('orient.mjs', {}, hooked, env).out));
  const dry = hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'Landed the fix.' }, hooked, { ...env, CLAUDE_KIT_GATE_DRY_RUN: '1' });
  ok('a gate dry run reads the state and writes none', dry.code === 2 && /UAT handoff overdue/i.test(dry.out));

  // --- the t verb
  const store = project('x');
  const noDo = script('t.mjs', ['uat', '--run', 'the game'], store);
  ok('t uat without what to do in it is refused with its usage', noDo.code === 2 && /usage: t uat/.test(noDo.err));
  const shot = script('t.mjs', ['uat', '--run', 'a screenshot of the cellar', '--do', 'look at it'], store);
  ok('t uat with a screenshot is refused', shot.code === 1 && /not a handoff/i.test(shot.err));
  const good = script('t.mjs', ['uat', '--run', 'cargo run -p road-generator', '--do', 'enter the house and read the room names'], store);
  ok('t uat records the handoff', good.code === 0 && /uat:/.test(good.out) && readHandoffs(rootOf(store)).length === 1);

  // --- an unadopted repo and an unbounded session stay silent
  const bare = adopted(false);
  mkdirSync(join(bare, 'x'), { recursive: true });
  ok('the Stop hook stays silent outside an adopted store', hook('flush.mjs', { hook_event_name: 'Stop', last_assistant_message: 'Done.' }, tmpDir('uat-bare-'), env).code === 0);
} finally {
  cleanup();
}
done();
