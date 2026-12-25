// For the tests of the hooks module: a session's `$` as Claude Code gives it, and the module's handlers called as it does.
//
//   session({ env, id, cwd, root }) -> { $, log, runs, slept }    `runs`: each program the module started, by its mode
//   send(event, $, e, below?) -> { answer, ran }                  `ran`: how often the rest of the chain ran

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

import { ENV, ROOT } from '../test-harness.mjs';
import { register } from './module.js';

const EXE = process.platform === 'win32' ? '.exe' : '';

/** For every service a test starts: when the test is killed, it ends by itself within two minutes, whatever Claude runs. */
export const ENDS_ALONE = { KIT_HOOKS_CLAUDE_CHECK: 'none', KIT_HOOKS_IDLE_MS: '60000', KIT_HOOKS_GONE_MS: '30000', RG_UNATTENDED: '1' };
export const UNLABELLED = "await agent('look', { effort: 1 });";
export const workflow = (script, id = 't1') => ({ tool: 'Workflow', tool_use_id: id, script });
export const later = (ms) => new Promise((settle) => setTimeout(settle, ms));

/** The built program `name` under CARGO_TARGET_DIR, debug or release; undefined when there is none. */
export function built(name) {
  const target = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
  return ['debug', 'release'].map((profile) => join(target, profile, `${name}${EXE}`)).find((file) => existsSync(file));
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

export function session({ env = {}, id = 'module-test', cwd, root = ROOT }) {
  const all = { ...ENV, CLAUDE_KIT_LIVE: '', ...env };
  const [log, runs, slept] = [[], [], { ms: 0 }];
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
    clock: { now: async () => Date.now(), sleep: async (ms) => { slept.ms += ms; await later(ms); } },
    http: {
      fetch: async (url, { method, headers, body, timeoutMs }) => {
        const r = await fetch(url, { method, headers, body, signal: AbortSignal.timeout(timeoutMs) });
        return { ok: r.ok, status: r.status, text: await r.text() };
      },
    },
    process: { run, hookEnv: async () => ({ CLAUDE_CODE_SESSION_ID: id, CLAUDE_PLUGIN_ROOT: root, CLAUDE_PROJECT_DIR: cwd }) },
    plugin: { root },
    session: { id: async () => id, cwd: async () => cwd, info: async () => ({ transcriptPath: join(cwd, 'none.jsonl') }) },
    ui: { log: async (text) => { log.push(text); } },
  };
  return { $, log, runs, slept };
}

export const handlers = {};
register((event, ...rest) => {
  const handle = rest.pop();
  const row = { matcher: rest[0]?.tool ?? '', handle };
  handlers[event] = row;
  return { catch: (rescue) => { row.rescue = rescue; } };
});

/** As in Claude Code, the `next` of a rescue gives what the handler's own call of it came to, and runs nothing again. */
export async function send(event, $, e, below = async () => ({ output: 'done' })) {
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

/** Ends the service of the folder `dir`. */
export async function switchOff(dir, waitMs = 20_000) {
  const lease = join(dir, 'service.json');
  writeFileSync(join(dir, 'off'), '');
  for (const until = Date.now() + waitMs; existsSync(lease) && Date.now() < until;) await later(50);
  return !existsSync(lease);
}
