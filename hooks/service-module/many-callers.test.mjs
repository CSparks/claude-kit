// Many sessions that ask at once while the service is slow, dead, dies during the call, is replaced or cannot be started: how many
// programs that starts, and that no gate passes a call it did not judge. Needs `cargo build -p hook-service`.
//
//   node hooks/service-module/many-callers.test.mjs [callers]     4 unless told; 40 is a load test for a quiet machine
//
// It starts one program a caller at most at any time, and ends every service it started.

import { createHmac, randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync, readdirSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { ROOT, cleanup, project, reporter, tmpDir } from '../test-harness.mjs';
import { ask } from './client.js';
import { ENDS_ALONE, UNLABELLED, built, later, send, session, switchOff, workflow } from './test-session.mjs';

const { ok, done } = reporter('many-callers');
const CALLERS = Number(process.argv[2]) || 4;
const SLOW_HEALTH_MS = 3_000;
const SLOW_ANSWER_MS = 1_000;
/** So many programs in five minutes are filed as an excess. */
const EXCESS_CALLERS = 40;
/** What Claude Code gives a hook for its own time, waits included. */
const OWN_TIME_MS = 10_000;
/** When all calls were answered in less than this, none gave up (START_WAIT_MS of client.js, less a few looks). */
const PATIENCE_MS = 6_500;
/** A first start fills the database beside it. */
const START_MS = 20_000;
/** Longer than the replaced services go on. */
const SETTLE_MS = 5_000;
const PROGRAM = built('hook-service');
const cwd = project('required');
const REFUSED = { status: 2, stdout: '', stderr: 'BLOCKED: Workflow script' };

/** A service of this process: `on` answers `(request, response, reply)` or leaves it. */
async function standIn(on) {
  const token = randomUUID();
  const server = createServer((asked, response) => {
    asked.resume().on('end', () => on(asked, response, (value) => {
      const json = JSON.stringify(value);
      response.setHeader('connection', 'close').end(`${createHmac('sha256', token).update(`${asked.headers['x-kit-nonce']}\n${json}`).digest('hex')}\n${json}`);
    }));
  });
  await new Promise((listening) => server.listen(0, '127.0.0.1', listening));
  return { lease: { pid: process.pid, port: server.address().port, token, root: 'stand-in' }, close: () => { server.close(); server.closeAllConnections(); } };
}

function machine(lease) {
  const dir = tmpDir('kit-many-');
  const place = join(dir, 'lease');
  mkdirSync(place);
  if (lease) writeFileSync(join(place, 'service.json'), JSON.stringify(lease));
  const bugs = project('required', 'KIT');
  const env = {
    CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: PROGRAM, CLAUDE_KIT_RUNTIME: join(dir, 'none'), CLAUDE_KIT_BUG_STORE: bugs,
    CLAUDE_KIT_DB: join(dir, 'kit.sqlite'), CLAUDE_KIT_TURN_STATE: join(dir, 'state'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'reap'), KIT_HOOKS_CHECK_MS: '100', KIT_HOOKS_LINGER_MS: '100', ...ENDS_ALONE,
  };
  return { place, env, bugs };
}

/** Callers without a pause while a second service takes over from the first, twice. */
async function aSwap() {
  const { place, env } = machine();
  const start = session({ env, id: randomUUID(), cwd });
  await send('session.start', start.$, {});
  const lease = () => (existsSync(join(place, 'service.json')) ? JSON.parse(readFileSync(join(place, 'service.json'), 'utf8')) : undefined);
  for (let waited = 0; waited < START_MS && !lease(); waited += 50) await later(50);
  const sessions = Array.from({ length: CALLERS }, () => session({ env: { ...env, KIT_HOOKS_LINGER_MS: '3000' }, id: randomUUID(), cwd }));
  let [isOver, made, unjudged] = [false, 0, 0];
  const calling = sessions.map(async ({ $ }) => {
    while (!isOver) {
      const { answer, ran } = await send('tool.call', $, workflow(UNLABELLED));
      made += 1;
      if (ran || !/BLOCKED: Workflow script/.test(answer.deny ?? '')) unjudged += 1;
    }
  });
  const pids = [lease().pid];
  for (const _ of ['first', 'second']) {
    const ran = await start.$.process.run([PROGRAM, '--root', ROOT, '--restart'], { env: { KIT_HOOKS_LINGER_MS: '3000' } });
    if (ran.exitCode !== 0) console.log(`  ${ran.stderr}`);
    pids.push(lease().pid);
  }
  await later(SETTLE_MS);
  isOver = true;
  await Promise.all(calling);
  const programs = sessions.flatMap(({ runs }) => runs);
  ok(`two swaps: ${made} calls, ${unjudged} unjudged, ${programs.length} programs`, new Set(pids).size === 3 && made > CALLERS && unjudged === 0 && programs.length === 0);
  await switchOff(place);
}

/** Every caller sends one call a gate has to refuse. */
async function fortyAtOnce({ env }) {
  const sessions = Array.from({ length: CALLERS }, () => session({ env, id: randomUUID(), cwd }));
  const started = performance.now();
  const answers = await Promise.all(sessions.map(({ $ }) => send('tool.call', $, workflow(UNLABELLED))));
  return {
    ms: Math.round(performance.now() - started),
    judged: answers.filter(({ answer, ran }) => ran === 0 && /BLOCKED: Workflow script/.test(answer.deny ?? '')).length,
    told: sessions.filter(({ log }) => log.some((line) => line.startsWith('hook service: none answers'))).length,
    programs: sessions.flatMap(({ runs }) => runs),
    longestWait: Math.max(...sessions.map(({ slept }) => slept.ms)),
    sessions,
  };
}

const say = (name, { ms, judged, programs, longestWait }) => console.log(`  ${name}: ${judged} of ${CALLERS} judged, ${programs.length} programs (${[...new Set(programs)].join(' ')}), ${ms} ms in all, longest own wait ${longestWait} ms`);

async function aSlowService() {
  const slow = await standIn((asked, _, reply) => setTimeout(() => reply(asked.url === '/health' ? { pid: 1 } : REFUSED), asked.url === '/health' ? SLOW_HEALTH_MS : SLOW_ANSWER_MS));
  const found = await fortyAtOnce(machine(slow.lease));
  say('slow', found);
  ok('a slow service is waited for: no program', found.judged === CALLERS && found.programs.length === 0 && found.told === 0);
  slow.close();
}

async function oneStart(name, place) {
  const found = await fortyAtOnce(place);
  say(name, found);
  // On a machine so loaded that the start takes longer than a hook may wait, each call that gave up starts its one program.
  const inTime = found.ms < PATIENCE_MS;
  ok(`${name}: ${inTime ? 'one program answers and starts the service, the other calls wait for that' : 'the start was slower than a hook may wait: one program an event at most'}`,
    found.judged === CALLERS && found.programs.every((mode) => mode === '--answer') && (inTime ? found.programs.length === 1 : found.programs.length <= CALLERS));
  ok(`${name}: no hook waits past its own time`, found.longestWait < OWN_TIME_MS);
  const after = await fortyAtOnce(place);
  ok(`${name}: from then on no program`, after.judged === CALLERS && after.programs.length === 0);
  ok(`${name}: the service ends`, await switchOff(place.place));
}

async function aServiceThatDies() {
  let died = 0;
  const dying = await standIn((asked, response, reply) => {
    if (asked.url === '/health') return reply({ pid: 1 });
    died += 1;
    return response.destroy();
  });
  const place = machine(dying.lease);
  const running = oneStart('dies during the call', place);
  await running;
  ok('dies during the call: it had the calls', died > 0);
  dying.close();
}

async function noServiceCanStart() {
  const place = machine();
  // Another start seems under way for as long as the test runs, so no service ever gets the lock.
  writeFileSync(join(place.place, 'starting.lock'), '');
  const first = await fortyAtOnce(place);
  say('cannot start', first);
  ok('cannot start: one program an event, and every call is judged', first.judged === CALLERS && first.programs.length === CALLERS && first.programs.every((mode) => mode === '--answer'));
  ok('cannot start: no hook waits past its own time', first.longestWait < OWN_TIME_MS);
  ok('cannot start: each session is told', first.told === CALLERS);
  const { $, log } = first.sessions[0];
  const lines = log.length;
  await send('tool.call', $, workflow(UNLABELLED));
  ok('cannot start: a session is told once', log.length === lines);
  const kept = readFileSync(join(place.place, 'fallbacks.jsonl'), 'utf8').trim().split('\n');
  ok('cannot start: each program is counted', kept.length === CALLERS + 1);
  const tickets = readdirSync(join(place.bugs, '.ai'), { recursive: true }).filter((name) => /\.md$/.test(name) && /hook service does not answer/.test(readFileSync(join(place.bugs, '.ai', name), 'utf8')));
  if (CALLERS >= EXCESS_CALLERS) ok(`cannot start: the excess is one ticket (${tickets.length})`, tickets.filter((name) => !/INDEX/.test(name)).length === 1);
  await switchOff(place.place);
}

/** What a hook keeps from before a command is in one service: its end goes there, though another has the lease. */
async function aCallAcrossASwap() {
  const seen = [];
  const answering = (name) => standIn((asked, _, reply) => {
    if (asked.url !== '/health') seen.push(`${name} ${asked.url}`);
    reply({ status: 0, stdout: '', stderr: '' });
  });
  const [first, second] = [await answering('first'), await answering('second')];
  const place = machine(first.lease);
  const { $, runs } = session({ env: place.env, id: 'across', cwd });
  const event = (hook_event_name, tool_use_id) => ask($, { hook_event_name, tool_use_id, session_id: 'across', tool_name: 'Bash', tool_input: {}, cwd });
  await event('PreToolUse', 'long');
  await event('PreToolUse', 'longer');
  writeFileSync(join(place.place, 'service.json'), JSON.stringify(second.lease));
  await event('PreToolUse', 'late');
  await event('PostToolUse', 'long');
  await event('PostToolUse', 'late');
  ok('the end of a call goes to the service that saw its start', seen.slice(2).join() === 'second /event/PreToolUse,first /event/PostToolUse,second /event/PostToolUse');
  first.close();
  await event('PostToolUseFailure', 'longer');
  ok('and to the new one when that is gone, with no program', seen.at(-1) === 'second /event/PostToolUseFailure' && runs.length === 0);
  second.close();
}

async function aNotice() {
  const one = await standIn((_, __, reply) => reply({ status: 0, stdout: '', stderr: '' }));
  const place = machine({ ...one.lease, notice: 'hook service: the kit copy abc did not take over' });
  const { $, log } = session({ env: place.env, id: 'noticed', cwd });
  const first = await send('tool.call', $, workflow('return 1;'));
  const second = await send('tool.call', $, workflow('return 1;'));
  ok('a notice of the lease reaches the agent and the transcript once', /did not take over/.test(first.answer.context?.join('') ?? '') && !second.answer.context && log.length === 1);
  one.close();
}

/** Nobody took the start of long ago in hand to its end. */
async function anOldClaim() {
  const place = machine();
  const claim = join(place.place, 'start.claim');
  writeFileSync(claim, '');
  const before = Date.now() / 1000 - 120;
  utimesSync(claim, before, before);
  const { $, runs } = session({ env: place.env, id: 'claims', cwd });
  await send('tool.call', $, workflow(UNLABELLED));
  for (let waited = 0; waited < OWN_TIME_MS && !existsSync(join(place.place, 'service.json')); waited += 50) await later(50);
  ok('a start given up long ago is taken in hand again', runs.join() === '--answer' && existsSync(join(place.place, 'service.json')) && !existsSync(claim));
  await switchOff(place.place);
}

const DEAD = { pid: 1, port: 1, token: 'gone', root: 'gone' };
try {
  await aSlowService();
  await aCallAcrossASwap();
  await aNotice();
  if (PROGRAM) {
    await oneStart('dead', machine(DEAD));
    await oneStart('never started', machine());
    await aServiceThatDies();
    await anOldClaim();
    await aSwap();
    await noServiceCanStart();
  } else {
    console.log('  not run: the cases with a program, no built hook-service');
  }
} finally {
  cleanup();
}
done();
