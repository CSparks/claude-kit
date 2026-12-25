// The hooks module from an event to its answer: against the built Rust service, with no service, and with neither the service nor
// the JavaScript hooks. A stand-in for the harness calls the module's handlers as Claude Code does.
// The service cases need `cargo build -p hook-service`; without the program they are named as not run.

import { execFile, spawnSync } from 'node:child_process';
import { createHmac, randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { copyFileSync, cpSync, existsSync,mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { ENV, HOOKS, ROOT, cleanup, hook, project, reporter, tmpDir } from '../test-harness.mjs';
import { wiredHooks } from '../lib/shared-run/shell-checks-list.mjs';
import { readAnswer } from './answer.js';
import { hooksFor } from './fallback.mjs';
import { register } from './module.js';
import { opened } from './proof.js';
import { sessionEnv } from './session-env.js';
import { withModule } from './trial.mjs';

const { ok, done } = reporter('service-module');
const EXE = process.platform === 'win32' ? '.exe' : '';
const BUILT = join(process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target'), 'debug', `hook-service${EXE}`);
const FORBIDDEN = 403;
const END_WAIT_MS = 10_000;
const LOOK_EVERY_MS = 50;
const UNLABELLED = "await agent('look', { effort: 1 });";
const SESSION = 'module-test';
const cwd = project('required');

const served = JSON.parse(readFileSync(join(HOOKS, 'service-module', 'served.json'), 'utf8'));
const read = (file) => readFileSync(file, 'utf8');

/** A session's `$`: `log` keeps the transcript lines, `runs` the processes the module started. */
function session(env, root = ROOT) {
  const all = { ...ENV, ...env };
  const log = [];
  const runs = [];
  const run = ([, ...args], { stdin = '', env: extra = {} } = {}) => new Promise((settle, fail) => {
    runs.push(args[0].split('/').pop());
    const child = execFile(process.execPath, args, { cwd, env: { ...all, ...extra } }, (error, stdout, stderr) => (
      error && typeof error.code !== 'number' ? fail(error) : settle({ exitCode: error?.code ?? 0, stdout, stderr })));
    child.stdin.on('error', () => {});
    child.stdin.end(stdin);
  });
  const $ = {
    env: { get: async (name) => all[name] },
    fs: {
      read: async (path) => read(path),
      exists: async (path) => existsSync(path),
      write: async (path, text) => { mkdirSync(join(path, '..'), { recursive: true }); writeFileSync(path, text); },
    },
    http: { fetch: async (url, { method, headers, body }) => { const r = await fetch(url, { method, headers, body }); return { ok: r.ok, status: r.status, text: await r.text() }; } },
    process: { run, hookEnv: async () => ({ CLAUDE_CODE_SESSION_ID: SESSION, CLAUDE_PLUGIN_ROOT: root, CLAUDE_PROJECT_DIR: cwd }) },
    plugin: { root },
    session: { id: async () => SESSION, cwd: async () => cwd, info: async () => ({ transcriptPath: join(cwd, 'none.jsonl') }) },
    ui: { log: async (text) => { log.push(text); } },
  };
  return { $, log, runs };
}

const handlers = {};
register((event, ...rest) => {
  const handle = rest.pop();
  const row = { matcher: rest[0]?.tool ?? '', handle };
  handlers[event] = row;
  return { catch: (rescue) => { row.rescue = rescue; } };
});

/**
 * One event through the module; `ran` counts how often the rest of the chain ran. As in Claude Code, the `next` of a rescue
 * gives what the handler's own call of it came to, and runs nothing again.
 */
async function send(event, $, e, below = async () => ({ output: 'done' })) {
  const { handle, rescue } = handlers[event];
  let ran = 0;
  let settled;
  const run = (given) => { ran += 1; settled = below(given); return settled; };
  const next = async (given) => { next.called = true; return run(given); };
  try {
    return { answer: await handle($, e, next), ran };
  } catch (error) {
    const again = Object.assign(async (given) => settled ?? run(given), { called: Boolean(next.called), error });
    return { answer: rescue ? await rescue($, e, again).catch((thrown) => ({ thrown })) : undefined, ran };
  }
}

const workflow = (script) => ({ tool: 'Workflow', tool_use_id: 't1', script });
const agentStart = { hook_event_name: 'SubagentStart', session_id: SESSION, agent_id: 'a1', agent_type: 'Explore', cwd };

async function bothEvents(name, env, expected) {
  const { $, runs, log } = session(env);
  const refused = await send('tool.call', $, workflow(UNLABELLED));
  ok(`${name}: an unlabelled workflow is refused and does not run`, refused.ran === 0 && /BLOCKED: Workflow script/.test(refused.answer.deny ?? ''));
  const passed = await send('tool.call', $, workflow('return 1;'));
  ok(`${name}: a workflow without agents runs once`, passed.ran === 1 && passed.answer.output === 'done');
  const guide = await send('classic.SubagentStart', $, agentStart);
  ok(`${name}: a new agent gets the gate guide`, guide.ran === 1 && /STANDING RULES/.test(guide.answer.additionalContext?.join('') ?? ''));
  ok(`${name}: ${expected ? 'the JavaScript hooks answered' : 'no process was started'}`, runs.filter((run) => run === 'fallback.mjs').length === expected);
  return { log, guide: guide.answer.additionalContext?.join('') };
}

async function theService() {
  if (!existsSync(BUILT)) return console.log('  not run: the service cases, no built hook-service');
  const dir = tmpDir('kit-hook-service-');
  const program = join(dir, `hook-service${EXE}`);
  copyFileSync(BUILT, program);
  const env = { CLAUDE_KIT_HOOK_SERVICE_DIR: join(dir, 'lease'), CLAUDE_KIT_HOOK_SERVICE_PROGRAM: program, KIT_HOOKS_CHECK_MS: '100', RG_UNATTENDED: '1' };
  const off = join(dir, 'lease', 'off');
  try {
    await send('session.start', session(env).$, {});
    ok('the module starts the service at session start', existsSync(join(dir, 'lease', 'service.json')));
    const lease = JSON.parse(read(join(dir, 'lease', 'service.json')));
    const byRust = await bothEvents('service', env, 0);
    await aFailingTool(env);
    const byJavaScript = await bothEvents('JavaScript', { ...env, CLAUDE_KIT_HOOK_SERVICE_DIR: join(dir, 'none') }, 3);
    ok('both give a new agent the same text', byRust.guide === byJavaScript.guide);

    const url = `http://127.0.0.1:${lease.port}/event/PreToolUse`;
    const body = JSON.stringify({ payload: { hook_event_name: 'PreToolUse' }, env: {}, cwd });
    const statusWith = async (headers) => (await fetch(url, { method: 'POST', headers: { 'x-kit-nonce': randomUUID(), ...headers }, body })).status;
    ok('a wrong, a missing and a web page\'s token are refused', (await Promise.all([
      statusWith({ 'x-kit-token': 'wrong' }), statusWith({}), statusWith({ 'x-kit-token': lease.token, origin: 'http://example.com' }),
    ])).every((status) => status === FORBIDDEN));

    const stale = tmpDir('kit-stale-lease-');
    writeFileSync(join(stale, 'service.json'), JSON.stringify({ ...lease, token: 'stale' }));
    await bothEvents('stale lease', { ...env, CLAUDE_KIT_HOOK_SERVICE_DIR: stale }, 3);
    writeFileSync(off, '');
    await bothEvents('switched off', env, 3);
    for (let waited = 0; waited < END_WAIT_MS && existsSync(join(dir, 'lease', 'service.json')); waited += LOOK_EVERY_MS) {
      await new Promise((later) => setTimeout(later, LOOK_EVERY_MS));
    }
    ok('switched off, the service ends', !existsSync(join(dir, 'lease', 'service.json')));
  } finally {
    writeFileSync(off, '');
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
  const dir = tmpDir('kit-impostor-');
  writeFileSync(join(dir, 'service.json'), JSON.stringify({ pid: 1, port: other.address().port, token: 'the-secret', root: ROOT }));
  await bothEvents('another program on the port', { CLAUDE_KIT_HOOK_SERVICE_DIR: dir, KIT_USER: 'the-user' }, 3);
  ok('it saw neither token nor event nor environment', seen.length > 0 && seen.every((text) => text.startsWith('GET /health') && !/the-secret|the-user|script/.test(text)));
  other.close();
}

/** A tool that throws, below a module whose service passed the call. */
async function aFailingTool(env) {
  const failure = new Error('the tool failed');
  const sent = await send('tool.call', session(env).$, workflow('return 1;'), async () => { throw failure; });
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

async function noAnswer() {
  const env = { CLAUDE_KIT_HOOK_SERVICE_DIR: join(tmpDir('kit-no-service-'), 'lease') };
  const { $, log } = session(env, tmpDir('kit-no-plugin-'));
  const call = await send('tool.call', $, workflow('return 1;'));
  ok('neither answers: the Workflow call is refused', call.ran === 0 && /check-id hook-service/.test(call.answer.deny ?? ''));
  const start = await send('classic.SubagentStart', $, agentStart);
  ok('neither answers: a new agent starts, and the transcript says no hook ran', start.ran === 1 && log.some((line) => /no hook of SubagentStart ran/.test(line)));
}

function theFallbackAlone() {
  const fallback = (input) => JSON.parse(spawnSync(process.execPath, [join(HOOKS, 'service-module', 'fallback.mjs')], { input, cwd, env: ENV, encoding: 'utf8' }).stdout);
  ok('the fallback refuses what it cannot read', ['', 'not JSON', '{}'].every((input) => fallback(input).status === 2));
  const reached = (event, tool_name) => hooksFor({ hook_event_name: event, tool_name }, served).map((row) => row.script).join();
  ok('a hook is reached by its whole tool name', reached('PreToolUse', 'Workflow') === 'workflow-gate.mjs' && reached('PreToolUse', 'WorkflowX') === '');
}

function theAnswer() {
  const json = (value) => ({ status: 0, stdout: JSON.stringify(value), stderr: '' });
  ok('a refusal by JSON is a refusal', readAnswer(json({ hookSpecificOutput: { permissionDecision: 'deny', permissionDecisionReason: 'no' } })).refusal === 'no'
    && readAnswer(json({ decision: 'block', reason: 'no' })).refusal === 'no');
  const throws = (answer) => { try { readAnswer(answer); return false; } catch { return true; } };
  ok('an answer that cannot be read throws', throws({}) && throws(null) && throws({ status: 0, stdout: '{ half' }));
  ok('changed input, context and notes are kept', JSON.stringify(readAnswer({ ...json({ systemMessage: 'm', hookSpecificOutput: { updatedInput: { a: 1 }, additionalContext: 'c' } }), stderr: 's' }))
    === JSON.stringify({ context: ['c'], notes: ['m', 's'], input: { a: 1 } }));
}

/** Claude Code's own reading of the module: what it refuses here never loads. */
function theValidator() {
  const plugin = tmpDir('kit-module-plugin-');
  mkdirSync(join(plugin, '.claude-plugin'));
  writeFileSync(join(plugin, '.claude-plugin', 'plugin.json'), JSON.stringify({ name: 'kit-service-module', version: '0.0.1', description: 'the module alone' }));
  cpSync(join(HOOKS, 'service-module'), join(plugin, 'hooks', 'service-module'), { recursive: true });
  writeFileSync(join(plugin, 'hooks', 'hooks.json'), JSON.stringify(withModule({ hooks: {} }, served)));
  const ran = spawnSync('claude', ['plugin', 'validate', plugin], { encoding: 'utf8', shell: process.platform === 'win32' });
  if (ran.error || !/Validating|Validation/.test(ran.stdout)) return console.log('  not run: Claude Code\'s validator is not here');
  ok(`Claude Code accepts the module${ran.status ? `: ${ran.stdout}${ran.stderr}` : ''}`, ran.status === 0);
}

async function theLists() {
  const lines = wiredHooks(join(HOOKS, 'hooks.json'));
  const isWired = ({ event, matcher, script }) => lines.some((line) => line.event === event && (line.matcher || '') === matcher && line.script === script);
  const inProcess = Boolean(JSON.parse(read(join(HOOKS, 'hooks.json'))).modules);
  ok('each served hook runs once: as a hooks.json line or in the module', served.every((row) => isWired(row) !== inProcess));
  const handled = Object.entries(handlers).filter(([event]) => event !== 'session.start')
    .map(([event, { matcher }]) => `${event === 'tool.call' ? 'PreToolUse' : event.replace('classic.', '')} ${matcher}`);
  ok('the module handles the served events and no other', handled.sort().join() === [...new Set(served.map((row) => `${row.event} ${row.matcher}`))].sort().join());

  // Not a session's: the service's own settings, a name the compiler reads, and names the Rust code only sets or matches.
  const notSent = /^(KIT_HOOKS_|KIT_T\d|KIT_STOP_|KIT_COMPARE_|(CLAUDE_KIT_HOOK_SERVICE_DIR|GIT_OPTIONAL_LOCKS|GIT_TERMINAL_PROMPT|CARGO_MANIFEST_DIR)$)|_$/;
  const crates = join(ROOT, 'rust', 'crates');
  const sources = readdirSync(crates, { recursive: true }).map((name) => name.replaceAll('\\', '/')).filter((name) => /^[^/]+\/src\/.*\.rs$/.test(name) && !/^hook-parity\/|(tests?|testing|tests\/.*)\.rs$/.test(name));
  const environmentName = /"((?:ANTHROPIC|BROKER|CARGO|CLAUDE|CODEX|GH|GIT|GITHUB|KIT|NODE|PLUGIN|RG|RUSTUP|XDG)_[A-Z0-9_]+)"|env\.(?:get|non_empty)\(\s*"(\w+)"/g;
  const names = sources.flatMap((name) => [...read(join(crates, name)).split('#[cfg(test)]')[0].matchAll(environmentName)].map((found) => found[1] ?? found[2]));
  const machine = read(join(crates, 'hook-service', 'src', 'session_env.rs')).match(/const MACHINE[^;]*;/)[0];
  const sent = await sessionEnv(session({}).$);
  const missing = [...new Set(names)].filter((name) => !notSent.test(name) && !(name in sent) && !machine.includes(`"${name.toUpperCase()}"`));
  ok(`the module sends each environment name the Rust hooks read, but those of the machine${missing.length ? ` (missing: ${missing.join(', ')})` : ''}`, names.length > 50 && !missing.length);
}

function theWiring() {
  const wiring = JSON.parse(read(join(HOOKS, 'hooks.json')));
  const commands = ({ hooks }) => Object.entries(hooks).flatMap(([event, groups]) => groups.flatMap(({ matcher = '', hooks: lines }) => lines.map((line) => `${event}|${matcher}|${line.command}`)));
  const [before, after] = [commands(wiring), commands(withModule(wiring, served))];
  const gone = before.filter((line) => !after.includes(line));
  ok('the module takes the place of the served lines and no other', gone.length === served.length
    && served.every((row) => gone.some((line) => line.startsWith(`${row.event}|${row.matcher}|`) && line.endsWith(row.script))));
  ok('one line is added, the guard at session start', after.filter((line) => !before.includes(line)).join().endsWith('service-module/loaded.mjs"') && after.length === before.length - served.length + 1);
}

function theGuard() {
  const dir = tmpDir('kit-loaded-');
  const env = { CLAUDE_KIT_HOOK_SERVICE_DIR: dir };
  const silent = hook('service-module/loaded.mjs', { hook_event_name: 'SessionStart', session_id: 'gone' }, cwd, env);
  ok('a session whose module did not load is told its gates are off', /KIT GATES OFF/.test(silent.out) && /workflow-gate\.mjs/.test(silent.out));
  writeFileSync(join(dir, 'loaded', 'here'), '');
  ok('a session whose module loaded is told nothing', hook('service-module/loaded.mjs', { hook_event_name: 'SessionStart', session_id: 'here' }, cwd, env).out === '');
}

try {
  theAnswer();
  await theLists();
  theValidator();
  theWiring();
  theFallbackAlone();
  theGuard();
  await theProof();
  await noAnswer();
  await theImpostor();
  await theService();
} finally {
  cleanup();
}
done();
