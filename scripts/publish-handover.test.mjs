#!/usr/bin/env node
// A publish, a step back and a restart while a session is calling (KIT-T2283): the service of the copy `current` names takes
// over at once, every call is judged by a service and none starts a program of its own. Everything lives in temporary folders;
// at most three services at a time, all ended with the test.
// Needs `cargo build -p hook-service -p kit-sync-data` (debug or release) under CARGO_TARGET_DIR; named as not run without.
// Run: node scripts/publish-handover.test.mjs

import { execFile, execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { ENV, ROOT, cleanup, project, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { ENDS_ALONE, UNLABELLED, callTool, later, send, session, switchOff, workflow } from '../hooks/service-module/test-session.mjs';
import { alive } from './runtime-publish-guard.mjs';
import { currentRuntime, publishRuntime } from './runtime-publish.mjs';
import { PROGRAM_PACKAGES, requiredPrograms } from './publish-programs.mjs';
import { tellService } from './publish-service.mjs';

const { ok, done } = reporter('publish-handover');
const EXE = process.platform === 'win32' ? '.exe' : '';
const TARGET = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
const BUILT = ['release', 'debug'].map((profile) => join(TARGET, profile)).find((dir) => PROGRAM_PACKAGES.every((name) => existsSync(join(dir, `${name}${EXE}`))));
const WAIT_MS = 60_000;
const LOOK_EVERY_MS = 25;
const home = tmpDir('kit-handover-home-');
const lease = tmpDir('kit-handover-lease-');
const runtimeRoot = tmpDir('kit-handover-runtime-');
const cwd = project('required');
const env = {
  ...ENV, CLAUDE_KIT_LIVE: '', CLAUDE_HOME: home, HOME: home, USERPROFILE: home, CLAUDE_KIT_RUNTIME: runtimeRoot, CLAUDE_KIT_HOOK_SERVICE_DIR: lease,
  CLAUDE_KIT_REGISTRY: join(home, 'registry.json'), CLAUDE_KIT_BUG_STORE: project('required', 'KIT'),
  KIT_HOOKS_LINGER_MS: '1500', ...ENDS_ALONE,
};
const { $, runs, log } = session({ env, id: 'handover', cwd });

const calls = { made: 0, unjudged: 0 };
/** One Workflow call a gate has to refuse. */
async function call() {
  const { answer, ran } = await callTool($, workflow(UNLABELLED));
  calls.made += 1;
  if (ran || !/BLOCKED: Workflow script/.test(answer.deny ?? '')) calls.unjudged += 1;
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
  await send('session.start', $, {});
  for (const until = Date.now() + WAIT_MS; !served() && Date.now() < until;) await later(LOOK_EVERY_MS);
  ok('a session starts the service of the published copy', serves(one, {}) && runs.join() === '--start');

  const first = served();
  commit('rust/note', 'the next version');
  const two = publish();
  const forward = await restart();
  ok(`after a publish the service of the new copy takes over at once: ${forward.said.trim()}`, forward.status === 0 && forward.said.includes(two) && serves(two, first));
  ok('the old service ends', await callUntil(() => !alive(first.pid)));

  const second = served();
  const back = await stepBack();
  ok('one step back, by its npm script alone, and the service of the earlier copy takes over', back.status === 0 && currentRuntime(runtimeRoot) === realpathSync(join(runtimeRoot, one)) && serves(one, second));
  for (const file of requiredPrograms(join(runtimeRoot, one))) ok(`the earlier copy still holds ${file}`, existsSync(join(runtimeRoot, one, 'bin', file)));

  // A copy from before the service holds no program.
  const third = served();
  writeFileSync(join(runtimeRoot, 'previous'), `${bare}\n`);
  const refused = await stepBack();
  ok('back before the service, the running one goes on and the command says so', refused.status === 1 && /holds no hook service/.test(refused.said) && served().pid === third.pid);

  ok(`no call fell back on a program of its own (${runs.length - 1})`, runs.length === 1);
  ok('the session was told nothing of the swaps', !log.some((line) => line.startsWith('hook service:')));
  ok(`every one of the ${calls.made} calls was refused as it must be`, calls.made > 5 && calls.unjudged === 0);
}

try {
  if (BUILT) await handover();
  else console.log('  not run: no built hook-service and kit-sync-data');
} finally {
  await switchOff(lease);
  cleanup();
}
done();
