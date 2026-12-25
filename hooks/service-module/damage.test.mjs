// What a power cut, a full disk or a hand leaves of the files the module and the service share: no damage may refuse a call that
// a check would have passed, and the damaged file is replaced or set aside. The first part needs no program; the second needs
// `cargo build -p hook-service` and has one service at a time, each ended with its case.

import { existsSync, mkdirSync, readFileSync, readdirSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, project, reporter, tmpDir } from '../test-harness.mjs';
import { readAnswer } from './answer.js';
import { typeOf } from './callers.js';
import { ENDS_ALONE, UNLABELLED, built, callTool, later, send, session, standIn, switchOff, workflow } from './test-session.mjs';

const { ok, done } = reporter('damage');
const BUILT = built('hook-service');
const START_MS = 20_000;
const NULS = 180;
/** Past the minute a lock holds. */
const LONG_AGO = Date.now() / 1000 - 120;
const cwd = project('required');
const DEAD = JSON.stringify({ pid: 1, port: 1, token: 'gone', root: 'gone' });

function machine() {
  const dir = tmpDir('kit-damage-');
  const place = join(dir, 'lease');
  mkdirSync(place);
  return { place, env: {
    CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: BUILT, CLAUDE_KIT_RUNTIME: join(dir, 'none'), CLAUDE_KIT_BUG_STORE: project('required', 'KIT'),
    CLAUDE_KIT_DB: join(dir, 'kit.sqlite'), CLAUDE_KIT_TURN_STATE: join(dir, 'state'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'reap'), KIT_HOOKS_CHECK_MS: '100', KIT_HOOKS_LINGER_MS: '100', ...ENDS_ALONE,
  } };
}

const text = (value) => (file) => writeFileSync(file, value);
const folder = (file) => mkdirSync(join(file, 'inside'), { recursive: true });
const LEASES = {
  'an empty service.json': text(''),
  'a service.json of NULs': text('\0'.repeat(NULS)),
  'a service.json cut in half': text(DEAD.slice(0, DEAD.length / 2)),
  'a service.json without a port': text('{"token":"t"}'),
  'a service.json that says null': text('null'),
  'a folder in the place of service.json': folder,
};

/** A program that passes stands for the real one: `$.process.run` is all that starts one. */
async function theClientAlone() {
  const passes = async () => ({ exitCode: 0, stdout: JSON.stringify({ status: 0, stdout: '', stderr: '' }), stderr: '' });
  const calls = async (damage, change = () => {}) => {
    const { place, env } = machine();
    damage(place);
    const one = session({ env: { ...env, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: 'stand-in' }, id: 'damage', cwd });
    const asked = [];
    one.$.process.run = async (command, { stdin }) => { asked.push({ mode: command.at(-1), ...JSON.parse(stdin) }); return passes(); };
    change(one.$);
    return { ...(await callTool(one.$, workflow('return 1;'))), asked, slept: one.slept.ms };
  };
  for (const [name, damage] of Object.entries(LEASES)) {
    const { ran, asked } = await calls((place) => damage(join(place, 'service.json')));
    ok(`${name}: the call is judged, and the one program is told to start a service`, ran === 1 && asked.length === 1 && asked[0].start === true && asked[0].why === 'service.json is damaged');
  }
  const full = await calls(() => {}, ($) => { $.fs.write = async () => { throw new Error('ENOSPC: no space left on device'); }; });
  ok('a full disk: the call is judged by the program, at once', full.ran === 1 && full.asked.length === 1 && full.slept === 0);
  const broken = await calls(() => {}, ($) => { $.clock.sleep = async () => { throw new Error('no clock'); }; $.fs.write = async () => ({ isSet: false }); });
  ok('no look for a service is possible: the call is judged by the program', broken.ran === 1 && broken.asked.length === 1 && /no clock/.test(broken.asked[0].why));
}

async function smallFiles() {
  const say = (content) => ({ fs: { read: async () => content } });
  const types = await Promise.all(['', '\0\0', 'null', '{"agentType"', '7'].map((content, at) => typeOf(say(content), `damaged-${at}`, 't.jsonl').catch((error) => error)));
  ok('a damaged record of an agent is no record', types.every((type) => type === undefined));
  const quoted = readAnswer({ status: 2, stdout: '', stderr: 'BLOCKED: the reply says "(check-id hook-input)"' }, 'Stop');
  ok('a refusal that quotes the words of an unread event stays a refusal', /the reply says/.test(quoted.refusal));
}

/** A service that has proved itself and is slow with one event is not replaced. */
async function aSlowEvent() {
  const silent = await standIn((asked, _, reply) => { if (asked.url === '/health') reply({ pid: 1 }); });
  const { place, env } = machine();
  writeFileSync(join(place, 'service.json'), JSON.stringify(silent.lease));
  const one = session({ env: { ...env, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: 'stand-in' }, id: 'slow', cwd });
  let [now, asked] = [Date.now(), undefined];
  one.$.clock.now = async () => now;
  const fetched = one.$.http.fetch;
  one.$.http.fetch = async (url, options) => {
    if (url.endsWith('/health')) return fetched(url, options);
    now += options.timeoutMs;
    throw new Error('timed out');
  };
  one.$.process.run = async (_, { stdin }) => { asked = JSON.parse(stdin); return { exitCode: 0, stdout: '{"status":0}', stderr: '' }; };
  const { ran } = await callTool(one.$, workflow('return 1;'));
  ok('a slow event is judged by the program and starts no second service', ran === 1 && asked.start === false && !existsSync(join(place, 'start.claim')));
  silent.close();
}

const PLACES = {
  ...Object.fromEntries(Object.entries(LEASES).map(([name, damage]) => [name, (place) => damage(join(place, 'service.json'))])),
  'folders in the place of the locks and records': (place) => ['start.claim', 'starting.lock', 'refused.json', 'proved.json', 'times.jsonl', 'fallbacks.jsonl'].forEach((name) => folder(join(place, name))),
  'files in the place of the folders': (place) => ['starts', 'loaded'].forEach((name) => writeFileSync(join(place, name), '')),
  'records of NULs, and a lock from before': (place) => {
    ['refused.json', 'proved.json', 'times.jsonl', 'fallbacks.jsonl', 'starting.lock'].forEach((name) => writeFileSync(join(place, name), '\0'.repeat(NULS)));
    utimesSync(join(place, 'starting.lock'), LONG_AGO, LONG_AGO);
  },
};
/** A folder where the claim belongs is found by the program of one event; the next event starts the service. */
const MOST_EVENTS = 6;

async function withTheProgram(name, damage) {
  const { place, env } = machine();
  damage(place);
  const { $, runs } = session({ env, id: 'damage', cwd });
  const lease = () => { try { return JSON.parse(readFileSync(join(place, 'service.json'), 'utf8')); } catch { return undefined; } };
  try {
    let judged = 0;
    await send('session.start', $, {});
    for (let event = 0; event < MOST_EVENTS; event += 1) {
      const { ran, answer } = await callTool($, workflow(UNLABELLED));
      judged += Number(ran === 0 && /BLOCKED: Workflow script/.test(answer.deny ?? ''));
    }
    for (let waited = 0; waited < START_MS && !lease(); waited += 50) await later(50);
    const before = runs.length;
    const last = await callTool($, workflow('return 1;'));
    ok(`${name}: every call is judged and a service serves again (${readdirSync(place).filter((file) => file.includes('.damaged-')).length} set aside)`,
      judged === MOST_EVENTS && Boolean(lease()?.token) && last.ran === 1 && runs.length === before);
  } finally {
    ok(`${name}: the service ends`, await switchOff(place));
  }
}

try {
  await theClientAlone();
  await smallFiles();
  await aSlowEvent();
  if (BUILT) {
    for (const [name, damage] of Object.entries(PLACES)) await withTheProgram(name, damage);
  } else {
    console.log('  not run: no built hook-service');
  }
} finally {
  cleanup();
}
done();
