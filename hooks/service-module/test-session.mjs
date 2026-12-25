// For the tests of the hooks module: a session's `$` as Claude Code gives it, and the module's handlers called as it does.
//
//   session({ env, id, cwd, root }) -> { $, log, debug, runs, slept }    `runs`: each program the module started, by its mode
//   send(event, $, e, below?, signal?) -> { answer, ran }                `ran`: how often the rest of the chain ran
//   callTool($, e, { below, tool, signal }) -> { answer, ran, classic }  a whole tool call: `ran` counts the tool, `classic` is
//                                                                        the PreToolUse result, `below` that of the hooks beneath

import { spawn } from 'node:child_process';
import { createHmac, randomUUID } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join } from 'node:path';

import { ENV, ROOT } from '../test-harness.mjs';
import { register } from './module.js';

const EXE = process.platform === 'win32' ? '.exe' : '';

/** For every service a test starts: when the test is killed, it ends by itself within two minutes, whatever Claude runs. */
export const ENDS_ALONE = { KIT_HOOKS_CLAUDE_CHECK: 'none', KIT_HOOKS_IDLE_MS: '60000', KIT_HOOKS_GONE_MS: '30000', RG_UNATTENDED: '1' };
export const UNLABELLED = "await agent('look', { effort: 1 });";
export const workflow = (script, id = 't1') => ({ tool: 'Workflow', tool_use_id: id, script });
export const later = (ms) => new Promise((settle) => setTimeout(settle, ms));

/** The built program `name` under CARGO_TARGET_DIR: that of KIT_TEST_PROFILE, or debug before release; undefined when there is none. */
export function built(name) {
  const target = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
  const { KIT_TEST_PROFILE: profile } = process.env;
  return (profile ? [profile] : ['debug', 'release']).map((profile) => join(target, profile, `${name}${EXE}`)).find((file) => existsSync(file));
}

/** As `$.fs.write` with `{ ifVersion: 0 }`: one of all the sessions of the machine makes the file. */
function claim(path, text) {
  try {
    writeFileSync(path, text, { flag: 'wx' });
    return { isSet: true };
  } catch {
    return { isSet: false };
  }
}

export function session({ env = {}, id = 'module-test', cwd, root = ROOT, transcriptPath = join(cwd, 'none.jsonl') }) {
  const all = { ...ENV, CLAUDE_KIT_LIVE: '', ...env };
  const [log, debug, runs, slept] = [[], [], [], { ms: 0 }];
  const run = ([program, ...args], { stdin = '', env: extra = {} } = {}) => new Promise((settle, fail) => {
    runs.push(args.at(-1));
    const child = spawn(program, args, { cwd, env: { ...all, ...extra }, windowsHide: true });
    let [stdout, stderr] = ['', ''];
    child.stdout.setEncoding('utf8').on('data', (text) => { stdout += text; });
    child.stderr.setEncoding('utf8').on('data', (text) => { stderr += text; });
    child.on('error', fail);
    child.on('close', (exitCode) => settle({ exitCode, stdout, stderr }));
    child.stdin.on('error', () => {});
    child.stdin.end(stdin);
  });
  const $ = {
    env: { get: async (name) => all[name] || undefined },
    fs: {
      read: async (path) => readFileSync(path, 'utf8'),
      exists: async (path) => existsSync(path),
      write: async (path, text, { ifVersion } = {}) => {
        mkdirSync(dirname(path), { recursive: true });
        if (ifVersion === 0) return claim(path, text);
        writeFileSync(path, text);
        return { isSet: true };
      },
      remove: async (path) => rmSync(path, { force: true }),
      stat: async (path) => { const { mtimeMs } = statSync(path); return { mtimeMs, version: mtimeMs, realPath: realpathSync(path) }; },
    },
    clock: { now: async () => Date.now(), sleep: async (ms, { signal } = {}) => { signal?.throwIfAborted(); slept.ms += ms; await later(ms); } },
    http: {
      fetch: async (url, { method, headers, body, timeoutMs }) => {
        const r = await fetch(url, { method, headers, body, signal: AbortSignal.timeout(timeoutMs) });
        return { ok: r.ok, status: r.status, text: await r.text() };
      },
    },
    process: { run, hookEnv: async () => ({ CLAUDE_CODE_SESSION_ID: id, CLAUDE_PLUGIN_ROOT: root, CLAUDE_PROJECT_DIR: cwd }) },
    plugin: { root },
    session: { id: async () => id, cwd: async () => cwd, info: async () => ({ transcriptPath }) },
    ui: { log: async (text, { to } = {}) => { (to === 'debug' ? debug : log).push(text); } },
  };
  return { $, log, debug, runs, slept };
}

/** By event; `tools`: those its matcher names, undefined for a hook without one. */
export const handlers = {};
register((event, ...rest) => {
  const handle = rest.pop();
  const row = { tools: rest[0]?.tool ?? rest[0]?.tool_name, handle };
  if (handlers[event]) throw new Error(`two hooks of ${event}: this stand-in runs one`);
  handlers[event] = row;
  return { catch: (rescue) => { row.rescue = rescue; } };
});

/** As in Claude Code, the `next` of a rescue gives what the handler's own call of it came to, and runs nothing again. */
export async function send(event, $, e, below = async () => ({}), signal = new AbortController().signal) {
  const { tools, handle, rescue } = handlers[event];
  if (tools && !tools.includes(e.tool ?? e.tool_name)) return { answer: await below(e), ran: 1 };
  let ran = 0;
  let settled;
  const run = (given) => { ran += 1; settled = below(given); return settled; };
  const next = Object.assign(async (given) => { next.called = true; return run(given); }, { signal });
  try {
    return { answer: await handle($, e, next), ran };
  } catch (error) {
    const again = Object.assign(async (given) => settled ?? run(given), { called: Boolean(next.called), error, signal });
    return { answer: rescue ? await rescue($, e, again).catch((thrown) => ({ thrown })) : undefined, ran };
  }
}

/** The PreToolUse event is raised inside `tool.call`, and says nothing of the agent the call is of. */
export async function callTool($, e, { below = async () => ({}), tool = async () => ({ output: 'done' }), signal } = {}) {
  let ran = 0;
  let classic;
  const { answer } = await send('tool.call', $, e, async ({ agentId, ...envelope }) => {
    classic = (await send('classic.PreToolUse', $, envelope, below, signal)).answer;
    if (classic.deny) return { deny: classic.deny };
    ran += 1;
    return tool({ ...envelope, ...classic.updatedInput });
  }, signal);
  return { answer, ran, classic };
}

/** A service of this process: `on` answers `(request, response, reply, body)` or leaves it. */
export async function standIn(on) {
  const token = randomUUID();
  const server = createServer((asked, response) => {
    let body = '';
    asked.setEncoding('utf8').on('data', (part) => { body += part; }).on('end', () => on(asked, response, (value) => {
      const json = JSON.stringify(value);
      response.setHeader('connection', 'close').end(`${createHmac('sha256', token).update(`${asked.headers['x-kit-nonce']}\n${json}`).digest('hex')}\n${json}`);
    }, body));
  });
  await new Promise((listening) => server.listen(0, '127.0.0.1', listening));
  return { lease: { pid: process.pid, port: server.address().port, token, root: 'stand-in' }, close: () => { server.close(); server.closeAllConnections(); } };
}

/** Ends the service of the folder `dir`. */
export async function switchOff(dir, waitMs = 20_000) {
  const lease = join(dir, 'service.json');
  writeFileSync(join(dir, 'off'), '');
  for (const until = Date.now() + waitMs; existsSync(lease) && Date.now() < until;) await later(50);
  return !existsSync(lease);
}
