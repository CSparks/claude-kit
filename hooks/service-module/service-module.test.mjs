// The hooks module from an event to its answer: by the built Rust service, by its program alone, and by neither.
// The cases with a program need `cargo build -p hook-service`; without it they are named as not run. At most two services at a
// time, all ended with the test.

import { spawnSync } from 'node:child_process';
import { createHmac, randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { HOOKS, ROOT, cleanup, hook, project, reporter, tmpDir } from '../test-harness.mjs';
import { readAnswer } from './answer.js';
import { opened } from './proof.js';
import { sessionEnv } from './session-env.js';
import { ENDS_ALONE, UNLABELLED, built, callTool, handlers, later, send, session as sessionOf, standIn, switchOff, workflow } from './test-session.mjs';
import { WIRING } from './trial.mjs';
import { WIRED_TOOLS } from './wiring.js';

const { ok, done } = reporter('service-module');
const BUILT = built('hook-service');
const FORBIDDEN = 403;
const START_WAIT_MS = 20_000;
const ENGINE_TEST_MS = 60_000;
const SESSION = 'module-test';
const cwd = project('required');

const read = (file) => readFileSync(file, 'utf8');

const session = (env, root = ROOT) => sessionOf({ env, root, id: SESSION, cwd });
const agentStart = { hook_event_name: 'SubagentStart', session_id: SESSION, agent_id: 'a1', agent_type: 'Explore', cwd };

/** `programs`: how many of the three events a program of its own may answer. */
async function bothEvents(name, env, programs) {
  const { $, runs, log } = session(env);
  const refused = await callTool($, workflow(UNLABELLED));
  ok(`${name}: an unlabelled workflow is refused and does not run`, refused.ran === 0 && /BLOCKED: Workflow script/.test(refused.answer.deny ?? ''));
  const passed = await callTool($, workflow('return 1;'));
  ok(`${name}: a workflow without agents runs once`, passed.ran === 1 && passed.answer.output === 'done');
  const guide = await send('classic.SubagentStart', $, agentStart);
  ok(`${name}: a new agent gets the gate guide`, guide.ran === 1 && /STANDING RULES/.test(guide.answer.additionalContext?.join('') ?? ''));
  const own = runs.filter((mode) => mode === '--answer').length;
  ok(`${name}: ${own} program(s) for three events`, own >= programs.least && own <= programs.most && own === runs.length);
  return { log, guide: guide.answer.additionalContext?.join('') };
}

const NONE = { least: 0, most: 0 };
const EACH = { least: 3, most: 3 };
/** The first event starts the service; on a slow machine a later one may still find none. */
const FIRST = { least: 1, most: 3 };

/** A machine of its own whose program is a copy: a running one cannot be built over. */
function machine(lease) {
  const dir = tmpDir('kit-hook-service-');
  const program = join(dir, basename(BUILT));
  copyFileSync(BUILT, program);
  const place = join(dir, 'lease');
  mkdirSync(place);
  if (lease) writeFileSync(join(place, 'service.json'), JSON.stringify(lease));
  return { place, env: {
    CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: program, CLAUDE_KIT_RUNTIME: join(dir, 'none'), CLAUDE_KIT_BUG_STORE: project('required', 'KIT'),
    CLAUDE_KIT_DB: join(dir, 'kit.sqlite'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'reap'), KIT_HOOKS_CHECK_MS: '100', KIT_HOOKS_LINGER_MS: '100', ...ENDS_ALONE,
  } };
}

async function theService() {
  const { place, env } = machine();
  const file = join(place, 'service.json');
  try {
    await send('session.start', session(env).$, {});
    for (let waited = 0; waited < START_WAIT_MS && !existsSync(file); waited += 50) await later(50);
    ok('the module starts the service at session start', existsSync(file));
    const lease = JSON.parse(read(file));
    const byService = await bothEvents('service', env, NONE);
    await aFailingTool(env);

    const url = `http://127.0.0.1:${lease.port}/event/PreToolUse`;
    const body = JSON.stringify({ payload: { hook_event_name: 'PreToolUse' }, env: {}, cwd });
    const statusWith = async (headers) => (await fetch(url, { method: 'POST', headers: { 'x-kit-nonce': randomUUID(), ...headers }, body })).status;
    ok('a wrong, a missing and a web page\'s token are refused', (await Promise.all([
      statusWith({ 'x-kit-token': 'wrong' }), statusWith({}), statusWith({ 'x-kit-token': lease.token, origin: 'http://example.com' }),
    ])).every((status) => status === FORBIDDEN));

    const live = session({ ...env, CLAUDE_KIT_LIVE: '1' });
    await callTool(live.$, workflow('return 1;'));
    const own = join(place, readdirSync(place).find((name) => name.startsWith('checkout-')) ?? 'none');
    for (let waited = 0; waited < START_WAIT_MS && !existsSync(join(own, 'service.json')); waited += 50) await later(50);
    ok('a working checkout has a service of its own and leaves the shared one alone', live.runs.join() === '--answer'
      && JSON.parse(read(join(own, 'service.json'))).token !== lease.token && JSON.parse(read(file)).token === lease.token);
    ok('the service of the checkout ends', await switchOff(own));

    const stale = machine({ ...lease, token: 'stale' });
    await bothEvents('stale lease', stale.env, FIRST);
    ok('the service started for it ends', await switchOff(stale.place));

    ok('switched off, the service ends', await switchOff(place));
    const byProgram = await bothEvents('switched off', env, EACH);
    ok('service and program give a new agent the same text', byService.guide === byProgram.guide);
    ok('switched off, no service is started', !existsSync(file));
  } finally {
    await switchOff(place);
  }
}

/** A dead service whose port another program took: it answers every request with a pass. */
async function theImpostor() {
  const seen = [];
  const other = createServer((asked, answer) => {
    let body = '';
    asked.on('data', (part) => { body += part; }).on('end', () => {
      seen.push(`${asked.method} ${asked.url} ${JSON.stringify(asked.headers)} ${body}`);
      answer.end(JSON.stringify({ status: 0, stdout: '', stderr: '' }));
    });
  });
  await new Promise((listening) => other.listen(0, '127.0.0.1', listening));
  const { place, env } = machine({ pid: 1, port: other.address().port, token: 'the-secret', root: ROOT });
  await bothEvents('another program on the port', { ...env, KIT_USER: 'the-user' }, FIRST);
  await switchOff(place);
  ok('it saw neither token nor event nor environment', seen.length > 0 && seen.every((text) => text.startsWith('GET /health') && !/the-secret|the-user|script/.test(text)));
  other.close();
}

/** A tool that throws, below a module whose service passed the call. */
async function aFailingTool(env) {
  const failure = new Error('the tool failed');
  const sent = await callTool(session(env).$, workflow('return 1;'), { tool: async () => { throw failure; } });
  ok('a Workflow that fails is run once, and its own failure is what comes back', sent.ran === 1 && sent.answer.thrown === failure);
}

async function theProof() {
  const by = (token, nonce, json) => `${createHmac('sha256', token).update(`${nonce}\n${json}`).digest('hex')}\n${json}`;
  const opens = (...args) => opened(...args).then((value) => value.status === 0, () => false);
  const long = 't'.repeat(100);
  ok('an answer is opened with its token and nonce', await opens('token', 'nonce', by('token', 'nonce', '{"status":0}')) && await opens(long, 'nonce', by(long, 'nonce', '{"status":0}')));
  ok('an answer of another token or nonce, a changed and a bare one are not', !(await opens('token', 'nonce', by('other', 'nonce', '{"status":0}')))
    && !(await opens('token', 'nonce', by('token', 'other', '{"status":0}'))) && !(await opens('token', 'nonce', by('token', 'nonce', '{"status":2}').replace('2}', '0}')))
    && !(await opens('token', 'nonce', '{"status":0}')));
}

/** A turn stopped while its call is judged; `knows`: whether the service has the request that tells it so. */
async function aStop(knows) {
  const id = 'toolu_01/x';
  const stop = new AbortController();
  const asked = [];
  let left;
  const slow = await standIn((request, response, reply) => {
    asked.push(`${request.method} ${request.url} ${request.headers['x-kit-token'] === slow.lease.token}`);
    if (request.url === '/health') return reply({ pid: 1 });
    if (request.url.startsWith('/cancel/')) {
      if (!knows) response.statusCode = 404;
      return reply({});
    }
    const pass = () => reply({ status: 0, stdout: '', stderr: '' });
    if (stop.signal.aborted) return pass();
    left = pass;
    return stop.abort();
  });
  const place = tmpDir('kit-stopped-');
  writeFileSync(join(place, 'service.json'), JSON.stringify(slow.lease));
  const { $, runs, log } = session({ CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_RUNTIME: join(place, 'none') });
  const call = await callTool($, workflow('return 1;', id), { signal: stop.signal });
  for (let waited = 0; waited < START_WAIT_MS && asked.length < 3; waited += 20) await later(20);
  const name = knows ? 'a stopped call tells the service' : 'a service without the stop request changes nothing for a stopped call';
  ok(name, call.ran === 0 && /the turn was stopped/.test(call.answer.deny ?? '') && asked[2] === `POST /cancel/${encodeURIComponent(id)} true`);
  left();
  await later(100);
  ok(`${name}: once, with no program and no notice`, asked.length === 3 && !runs.length && !log.length && !existsSync(join(place, 'start.claim')));
  const next = await callTool($, workflow('return 1;', 'next'));
  ok(`${name}: the next call is judged as ever`, next.ran === 1 && asked.slice(3).join() === 'GET /health false,POST /event/PreToolUse true');
  slow.close();
}

async function noAnswer() {
  const dir = tmpDir('kit-no-service-');
  const env = { CLAUDE_KIT_HOOK_SERVICE_DIR: join(dir, 'lease'), CLAUDE_KIT_RUNTIME: join(dir, 'none') };
  const { $, log } = session(env, tmpDir('kit-no-plugin-'));
  const call = await callTool($, workflow('return 1;'));
  ok('neither answers: the Workflow call is refused', call.ran === 0 && /check-id hook-service/.test(call.answer.deny ?? ''));
  const start = await send('classic.SubagentStart', $, agentStart);
  ok('neither answers: a new agent starts, and the transcript says no hook ran', start.ran === 1 && log.some((line) => /no hook of this SubagentStart event ran/.test(line)));
}

function theAnswer() {
  const json = (value) => ({ status: 0, stdout: JSON.stringify(value), stderr: '' });
  ok('a refusal by JSON is a refusal', readAnswer(json({ hookSpecificOutput: { permissionDecision: 'deny', permissionDecisionReason: 'no' } })).refusal === 'no'
    && readAnswer(json({ decision: 'block', reason: 'no' })).refusal === 'no');
  const throws = (answer) => { try { readAnswer(answer); return false; } catch { return true; } };
  ok('an answer that cannot be read throws', throws({}) && throws(null) && throws({ status: 0, stdout: '{ half' }));
  ok('changed input, context and notes are kept', JSON.stringify(readAnswer({ ...json({ systemMessage: 'm', hookSpecificOutput: { updatedInput: { a: 1 }, additionalContext: 'c' } }), stderr: 's' }))
    === JSON.stringify({ context: ['c'], notes: ['m'], unseen: ['s'], input: { a: 1 } }));
}

/** Claude Code's own reading of the module: what it refuses here never loads. */
function theValidator() {
  const plugin = tmpDir('kit-module-plugin-');
  mkdirSync(join(plugin, '.claude-plugin'));
  writeFileSync(join(plugin, '.claude-plugin', 'plugin.json'), JSON.stringify({ name: 'kit-service-module', version: '0.0.1', description: 'the module alone' }));
  cpSync(join(HOOKS, 'service-module'), join(plugin, 'hooks', 'service-module'), { recursive: true });
  writeFileSync(join(plugin, 'hooks', 'hooks.json'), JSON.stringify(WIRING));
  const ran = spawnSync('claude', ['plugin', 'validate', plugin], { encoding: 'utf8', shell: process.platform === 'win32' });
  if (ran.error || !/Validating|Validation/.test(ran.stdout)) return console.log('  not run: Claude Code\'s validator is not here');
  ok(`Claude Code accepts the module${ran.status ? `: ${ran.stdout}${ran.stderr}` : ''}`, ran.status === 0);
  const tested = spawnSync('claude', ['plugin', 'test', plugin], { encoding: 'utf8', shell: process.platform === 'win32', timeout: ENGINE_TEST_MS });
  const [, passed = '0'] = /(\d+) pass/.exec(`${tested.stdout}${tested.stderr}`) ?? [];
  ok(`its engine raises and reads the events as the module takes them (${passed} cases)${tested.status ? `: ${tested.stdout}${tested.stderr}` : ''}`, tested.status === 0 && Number(passed) > 0);
}

async function theLists() {
  const events = [...read(join(ROOT, 'rust/crates/hook-core/src/payload.rs')).matchAll(/Event::\w+ => "(\w+)"/g)].map((found) => found[1]);
  const handled = Object.keys(handlers).filter((name) => name.startsWith('classic.')).map((name) => name.replace('classic.', ''));
  ok('the module handles every event that hooks are wired to, and no other', events.length === 9 && handled.sort().join() === events.sort().join());
  ok('it hears the tools hooks are wired to, and no other', Object.entries(WIRED_TOOLS).every(([event, tools]) => handlers[`classic.${event}`].tools?.join() === tools?.join())
    && handlers['tool.call'].tools.join() === WIRED_TOOLS.PreToolUse.join());

  // Not a session's: the settings of the service, of Codex's program and of the build runner (kit-build), which reads them in the
  // process of the build, a name the compiler reads, and names the Rust code only sets, takes away or matches.
  const notSent = /^(KIT_HOOKS_|KIT_T\d|KIT_STOP_|KIT_COMPARE_|(CLAUDE_KIT_BUILD_WIDTH|CLAUDE_KIT_COMMIT_FREE_BYTES|CLAUDE_KIT_GAME_RUNNING|CLAUDE_KIT_HOOK_SERVICE_DIR|CLAUDE_KIT_CODEX_LIMIT_MS|CLAUDE_KIT_INDEXER|CARGO_MANIFEST_DIR|NODE_PATH|GIT_(CONFIG_COUNT|OPTIONAL_LOCKS|TERMINAL_PROMPT|EDITOR|SEQUENCE_EDITOR|OBJECT_DIRECTORY|ALTERNATE_OBJECT_DIRECTORIES|NAMESPACE|PREFIX))$)|_$/;
  const crates = join(ROOT, 'rust', 'crates');
  const sources = readdirSync(crates, { recursive: true }).map((name) => name.replaceAll('\\', '/')).filter((name) => /^[^/]+\/src\/.*\.rs$/.test(name) && !/^(hook-parity|kit-build)\/|(tests?|testing|tests\/.*)\.rs$/.test(name));
  const environmentName = /"((?:ANTHROPIC|BROKER|CARGO|CLAUDE|CODEX|GH|GIT|GITHUB|KIT|NODE|PLUGIN|RG|RUSTUP|XDG)_[A-Z0-9_]+)"|env\.(?:get|non_empty)\(\s*"(\w+)"/g;
  const names = sources.flatMap((name) => [...read(join(crates, name)).split('#[cfg(test)]')[0].matchAll(environmentName)].map((found) => found[1] ?? found[2]));
  const machine = read(join(crates, 'hook-service', 'src', 'session_env.rs')).match(/const MACHINE[^;]*;/)[0];
  const sent = await sessionEnv(session({}).$);
  const missing = [...new Set(names)].filter((name) => !notSent.test(name) && !(name in sent) && !machine.includes(`"${name.toUpperCase()}"`));
  ok(`the module sends each environment name the Rust hooks read, but those of the machine${missing.length ? ` (missing: ${missing.join(', ')})` : ''}`, names.length > 50 && !missing.length);
}

function theWiring() {
  const commands = Object.values(WIRING.hooks).flat().flatMap(({ hooks }) => hooks.map(({ command }) => command));
  ok('hooks.json with the service names the module and the command that watches over it, no other', WIRING.modules.join() === './service-module/module.js'
    && commands.join() === 'node "${CLAUDE_PLUGIN_ROOT}/hooks/service-module/loaded.mjs"' && Object.keys(WIRING.hooks).join() === 'SessionStart' && !WIRING.hooks.SessionStart[0].matcher);
}

function theGuard() {
  const dir = tmpDir('kit-loaded-');
  const env = { CLAUDE_KIT_HOOK_SERVICE_DIR: dir };
  const silent = hook('service-module/loaded.mjs', { hook_event_name: 'SessionStart', session_id: 'gone' }, cwd, env);
  ok('a session whose module did not load is told its gates are off', /KIT GATES OFF/.test(JSON.parse(silent.out).systemMessage) && /no kit hook runs/.test(JSON.parse(silent.out).hookSpecificOutput.additionalContext));
  writeFileSync(join(dir, 'loaded', 'here'), '');
  ok('a session whose module loaded is told nothing', hook('service-module/loaded.mjs', { hook_event_name: 'SessionStart', session_id: 'here' }, cwd, env).out === '');
  ok('a later start of that session needs a sign of its own', !existsSync(join(dir, 'loaded', 'here')));
}

try {
  theAnswer();
  await theLists();
  theValidator();
  theWiring();
  theGuard();
  await theProof();
  await noAnswer();
  await aStop(true);
  await aStop(false);
  if (BUILT) {
    await theImpostor();
    await theService();
  } else {
    console.log('  not run: the cases with a program, no built hook-service');
  }
} finally {
  cleanup();
}
done();
