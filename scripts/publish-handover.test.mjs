#!/usr/bin/env node
// A publish, a step back and a restart while a session is calling (KIT-T2283): the service of the copy `current` names takes
// over at once, every call is judged by a service and none starts a program of its own. Everything lives in temporary folders;
// at most three services at a time, all ended with the test.
// Needs `cargo build -p hook-service -p kit-sync-data` (debug or release) under CARGO_TARGET_DIR; named as not run without.
// Run: node scripts/publish-handover.test.mjs

import { execFile, execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, statSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { ENV, ROOT, cleanup, project, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { alive } from './runtime-publish-guard.mjs';
import { currentRuntime, publishRuntime } from './runtime-publish.mjs';
import { requiredPrograms } from './publish-programs.mjs';
import { tellService } from './publish-service.mjs';

const { ok, done } = reporter('publish-handover');
const TARGET = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
const CLIENT = requiredPrograms(ROOT).find((file) => file.startsWith('kit-hook'));
const builtAt = (dir) => statSync(join(dir, CLIENT)).mtimeMs;
/** The profile built last: the other one may hold programs of an earlier commit. */
const BUILT = ['release', 'debug'].map((profile) => join(TARGET, profile))
  .filter((dir) => requiredPrograms(ROOT).every((file) => existsSync(join(dir, file)))).sort((a, b) => builtAt(b) - builtAt(a))[0];
const WAIT_MS = 60_000;
const LOOK_EVERY_MS = 25;
const home = tmpDir('kit-handover-home-');
const lease = tmpDir('kit-handover-lease-');
const runtimeRoot = tmpDir('kit-handover-runtime-');
const cwd = project('required');
const env = {
  ...ENV, CLAUDE_KIT_LIVE: '', CLAUDE_HOME: home, HOME: home, USERPROFILE: home, CLAUDE_KIT_RUNTIME: runtimeRoot, CLAUDE_KIT_HOOK_SERVICE_DIR: lease,
  CLAUDE_KIT_REGISTRY: join(home, 'registry.json'), CLAUDE_KIT_BUG_STORE: project('required', 'KIT'),
  KIT_HOOKS_LINGER_MS: '1500',
  // When the test is killed its services end by themselves within two minutes, whatever Claude runs.
  KIT_HOOKS_CLAUDE_CHECK: 'none', KIT_HOOKS_IDLE_MS: '60000', KIT_HOOKS_GONE_MS: '30000', RG_UNATTENDED: '1',
};
const later = (ms) => new Promise((settle) => setTimeout(settle, ms));

/** What Claude Code says of a call whose line could not run (`onFailure` of hooks.json). */
const LOST = 'the line failed';

/** A hook line of the published copy, as Claude Code runs it: what it printed. */
function hook(event, payload) {
  const program = join(runtimeRoot, 'current', 'bin', 'kit-hook');
  return new Promise((settle) => {
    const child = spawn(program, ['claude', event], { cwd, env: { ...process.env, ...env }, windowsHide: true });
    let printed = '';
    child.stdout.setEncoding('utf8').on('data', (text) => { printed += text; });
    child.on('error', () => settle(LOST)).on('close', () => settle(printed));
    child.stdin.on('error', () => {});
    child.stdin.end(JSON.stringify({ hook_event_name: event, session_id: 'handover', cwd, ...payload }));
  });
}

const calls = { made: 0, unjudged: 0, told: 0, lost: 0 };
/** One Workflow call a gate has to refuse. */
async function call() {
  const printed = await hook('PreToolUse', { tool_name: 'Workflow', tool_use_id: 't1', tool_input: { script: "await agent('look', { effort: 1 });" } });
  calls.made += 1;
  if (printed === LOST) calls.lost += 1;
  else if (!/"deny".*BLOCKED: Workflow script/s.test(printed)) calls.unjudged += 1;
  if (printed.includes('hook service: ')) calls.told += 1;
}

/** The events a program of its own answered. */
const fallbacks = () => (existsSync(join(lease, 'fallbacks.jsonl')) ? readFileSync(join(lease, 'fallbacks.jsonl'), 'utf8').trim().split('\n').length : 0);

async function switchOff() {
  writeFileSync(join(lease, 'off'), '');
  for (const until = Date.now() + WAIT_MS; served() && Date.now() < until;) await later(LOOK_EVERY_MS);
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

/** One of the npm scripts as a program of its own, calls going on beside it. */
async function command(npmScript, file, ...args) {
  let ended;
  const options = { env: { ...process.env, ...env, npm_lifecycle_event: npmScript }, windowsHide: true };
  execFile(process.execPath, [join(ROOT, 'scripts', file), ...args], options, (error, stdout, stderr) => { ended = { status: error?.code ?? 0, said: `${stdout}${stderr}` }; });
  await callUntil(() => ended);
  return ended;
}
const restart = () => command('service:restart', 'publish-service.mjs');
const stepBack = () => command('publish:back', 'runtime-publish.mjs', '--back');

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
const serves = (sha, before) => { const now = served(); return !!now && basename(now.root) === sha && now.pid !== before.pid; };

async function handover() {
  git('init', '-q');
  git('config', 'user.email', 't@t');
  git('config', 'user.name', 't');
  commit('readme', 'before the service');
  const bare = publish();
  commit('rust/Cargo.toml', '[workspace]\n');
  const one = publish();
  ok('a publish starts no service where none runs', tellService(join(runtimeRoot, 'current'), env).text === '' && !served());
  await hook('SessionStart', { source: 'startup' });
  for (const until = Date.now() + WAIT_MS; !served() && Date.now() < until;) await later(LOOK_EVERY_MS);
  ok('a session starts the service of the published copy', serves(one, {}) && fallbacks() === 1);

  const first = served();
  commit('rust/note', 'the next version');
  const two = publish();
  const forward = await restart();
  ok(`after a publish the service of the new copy takes over at once: ${forward.said.trim()}`, forward.status === 0 && forward.said.includes(two) && serves(two, first));
  ok('the old service ends', await callUntil(() => !alive(first.pid)));

  const second = served();
  const back = await stepBack();
  ok(`one step back, by its npm script alone, and the service of the earlier copy takes over: ${back.said.trim()}`, back.status === 0 && realpathSync.native(currentRuntime(runtimeRoot)) === realpathSync.native(join(runtimeRoot, one)) && serves(one, second));
  for (const file of requiredPrograms(join(runtimeRoot, one))) ok(`the earlier copy still holds ${file}`, existsSync(join(runtimeRoot, one, 'bin', file)));

  ok(`no call was refused for a line that could not run (${calls.lost})`, calls.lost === 0);

  // A copy from before the service holds no program.
  const third = served();
  writeFileSync(join(runtimeRoot, 'previous'), `${bare}\n`);
  const refused = await stepBack();
  ok('back before the service, the running one goes on and the command says so', refused.status === 1 && /holds no hook service/.test(refused.said) && served().pid === third.pid);
  const { lost } = calls;
  await call();
  ok('that copy has no client either, so each call is refused until a later copy is current', calls.lost === lost + 1);

  ok(`no call fell back on a program of its own (${fallbacks() - 1})`, fallbacks() === 1);
  ok('the session was told nothing of the swaps', calls.told === 0);
  ok(`every one of the ${calls.made} calls was refused as it must be`, calls.made > 5 && calls.unjudged === 0);
}

try {
  if (BUILT) await handover();
  else console.log('  not run: no built hook-service and kit-sync-data');
} finally {
  await switchOff();
  cleanup();
}
done();
