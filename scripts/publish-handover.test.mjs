#!/usr/bin/env node
// A publish and a step back while a session is calling (KIT-T2283): the running hook service hands over to the program of
// the copy `current` names, and no call goes unjudged on the way. Everything lives in temporary folders, its own service too.
// Needs `cargo build -p hook-service -p kit-sync-data` (debug or release) under CARGO_TARGET_DIR; named as not run without.
// Run: node scripts/publish-handover.test.mjs

import { execFile, execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { ENV, ROOT, cleanup, project, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { register } from '../hooks/service-module/module.js';
import { kitRoot } from '../hooks/service-module/start.mjs';
import { alive } from './runtime-publish-guard.mjs';
import { currentRuntime, goBack, publishRuntime } from './runtime-publish.mjs';
import { PROGRAM_PACKAGES, requiredPrograms } from './publish-programs.mjs';

const { ok, done } = reporter('publish-handover');
const EXE = process.platform === 'win32' ? '.exe' : '';
const TARGET = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
const BUILT = ['release', 'debug'].map((profile) => join(TARGET, profile)).find((dir) => PROGRAM_PACKAGES.every((name) => existsSync(join(dir, `${name}${EXE}`))));
const WAIT_MS = 20_000;
const LOOK_EVERY_MS = 25;
const UNLABELLED = "await agent('look', { effort: 1 });";

const later = (ms) => new Promise((settle) => setTimeout(settle, ms));
const home = tmpDir('kit-handover-home-');
const lease = tmpDir('kit-handover-lease-');
const runtimeRoot = tmpDir('kit-handover-runtime-');
const cwd = project('required');
// CLAUDE_KIT_PARITY_RUN: the JavaScript hooks judge here even while a checkout's hooks are switched off.
const env = {
  ...ENV, CLAUDE_HOME: home, HOME: home, USERPROFILE: home, CLAUDE_KIT_RUNTIME: runtimeRoot, CLAUDE_KIT_HOOK_SERVICE_DIR: lease,
  KIT_HOOKS_CHECK_MS: '100', CLAUDE_KIT_PARITY_RUN: '1', RG_UNATTENDED: '1',
};

const runs = [];
const run = ([, ...args], { stdin = '', env: extra = {} } = {}) => new Promise((settle, fail) => {
  runs.push(basename(args[0]));
  const child = execFile(process.execPath, args, { cwd, env: { ...env, ...extra } }, (error, stdout, stderr) => (
    error && typeof error.code !== 'number' ? fail(error) : settle({ exitCode: error?.code ?? 0, stdout, stderr })));
  child.stdin.on('error', () => {});
  child.stdin.end(stdin);
});
const $ = {
  env: { get: async (name) => env[name] },
  fs: { read: async (path) => readFileSync(path, 'utf8'), exists: async (path) => existsSync(path), write: async () => {} },
  http: { fetch: async (url, { method, headers, body }) => { const r = await fetch(url, { method, headers, body }); return { ok: r.ok, status: r.status, text: await r.text() }; } },
  process: { run, hookEnv: async () => ({ CLAUDE_CODE_SESSION_ID: 'handover', CLAUDE_PLUGIN_ROOT: ROOT }) },
  plugin: { root: ROOT },
  session: { id: async () => 'handover', cwd: async () => cwd, info: async () => ({ transcriptPath: join(cwd, 'none.jsonl') }) },
  ui: { log: async () => {} },
};

let judge;
register((event, ...rest) => {
  const handle = rest.pop();
  if (event === 'tool.call') judge = handle;
  return { catch: () => {} };
});

const calls = { made: 0, unjudged: 0 };
/** One Workflow call a gate has to refuse; `true` when the service answered it, not the JavaScript hooks. */
async function call() {
  const before = runs.filter((name) => name === 'fallback.mjs').length;
  let ran = false;
  const answer = await judge($, { tool: 'Workflow', tool_use_id: 't', script: UNLABELLED }, async () => { ran = true; return {}; });
  calls.made += 1;
  if (ran || !/BLOCKED: Workflow script/.test(answer.deny ?? '')) calls.unjudged += 1;
  return runs.filter((name) => name === 'fallback.mjs').length === before;
}

const served = () => {
  try { return JSON.parse(readFileSync(join(lease, 'service.json'), 'utf8')); } catch { return null; }
};

/** Calls all the while, until `reached` holds. */
async function callUntil(reached) {
  for (const until = Date.now() + WAIT_MS; Date.now() < until;) {
    await call();
    if (reached()) return true;
    await later(LOOK_EVERY_MS);
  }
  return false;
}

const repo = tmpDir('kit-handover-repo-');
const git = (...args) => execFileSync('git', args, { cwd: repo, encoding: 'utf8' }).trim();
const commit = (path, text) => {
  mkdirSync(join(repo, path, '..'), { recursive: true });
  writeFileSync(join(repo, path), text);
  git('add', '.');
  git('commit', '-qm', text);
};
const programs = (tree) => {
  mkdirSync(join(tree, 'bin'), { recursive: true });
  for (const file of requiredPrograms(tree)) copyFileSync(join(BUILT, file), join(tree, 'bin', file));
};
const publish = () => publishRuntime({ repo, runtimeRoot, lines: [], projects: {}, build: programs }).sha;
// ENV runs the checkout's JavaScript hooks (CLAUDE_KIT_LIVE=1); a session picks its service's copy without that.
const sessionRoot = () => kitRoot({ ...env, CLAUDE_KIT_LIVE: '' });
const start = () => {
  const root = sessionRoot();
  return spawnSync(join(root, 'bin', `hook-service${EXE}`), ['--root', root, '--start'], { env, encoding: 'utf8', timeout: WAIT_MS, windowsHide: true });
};
const serves = (sha, pid) => () => { const now = served(); return !!now && basename(now.root) === sha && now.pid !== pid; };

async function handover() {
  git('init', '-q');
  git('config', 'user.email', 't@t');
  git('config', 'user.name', 't');
  commit('readme', 'before the service');
  const bare = publish();
  commit('rust/Cargo.toml', '[workspace]\n');
  const one = publish();
  ok('a session is started from the published copy that holds the program', sessionRoot() === realpathSync(join(runtimeRoot, one)));
  const started = start();
  ok(`the published program serves its copy ${started.stderr ?? ''}`, started.status === 0 && serves(one)());
  ok('the service answers, no process of the JavaScript hooks', await call());

  const first = served();
  commit('rust/note', 'the next version');
  const two = publish();
  ok('after a publish the service of the new copy takes over', await callUntil(serves(two, first.pid)));
  ok('the new service answers', await call());
  ok('the old service ends', await callUntil(() => !alive(first.pid)));

  const second = served();
  goBack(runtimeRoot);
  ok('one step back and the service of the earlier copy takes over', currentRuntime(runtimeRoot) === realpathSync(join(runtimeRoot, one)) && await callUntil(serves(one, second.pid)));
  ok('it answers', await call());

  // A copy from before the service holds no program.
  commit('rust/note', 'a third version');
  publish();
  ok('the third takes over', await callUntil(serves(basename(currentRuntime(runtimeRoot)))));
  const third = served();
  for (const file of requiredPrograms(join(runtimeRoot, one))) ok(`the earlier copy still holds ${file}`, existsSync(join(runtimeRoot, one, 'bin', file)));
  // The bare copy is three steps back: named here as the one to return to.
  writeFileSync(join(runtimeRoot, 'previous'), `${bare}\n`);
  goBack(runtimeRoot);
  ok('back before the service, it ends', await callUntil(() => served() === null && !alive(third.pid)));
  ok('the JavaScript hooks answer', !(await call()));

  ok(`every one of the ${calls.made} calls was refused as it must be`, calls.made > 5 && calls.unjudged === 0);
}

try {
  if (BUILT) await handover();
  else console.log('  not run: no built hook-service and kit-sync-data');
} finally {
  writeFileSync(join(lease, 'off'), '');
  for (let waited = 0; served() && alive(served().pid) && waited < WAIT_MS; waited += LOOK_EVERY_MS) await later(LOOK_EVERY_MS);
  cleanup();
}
done();
