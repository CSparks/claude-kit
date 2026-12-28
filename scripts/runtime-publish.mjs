#!/usr/bin/env node
// runtime-publish.mjs — seal the COMMITTED kit tree into a runtime directory sessions run from
// (KIT-T450). Writers edit the repo; every other session loads scripts and hooks from
// `<runtime>/current`, so a half-edited file is never loaded.
//
//   npm run publish:runtime        # exports HEAD and moves `current`, runs no tests (KIT-D162): the ONLY way `current` moves.
//                                  # The working tree is never published (KIT-T510). Refuses, `current` unmoved, while agent/skill/
//                                  # command text differs from the plugin cache under an unchanged version (KIT-T1071).
//   npm run publish:back           # one step back: `current` returns to the copy it left; run again to come forward.
//   node scripts/runtime-publish.mjs [--runtime <dir>] [--keep N]   # refuses outside that npm script
//   npm run publish:followup       # a test run of an export of HEAD the maintainer starts by hand (publish-followup.mjs).
//
// Layout: <runtime>/<sha>/ (immutable `git archive HEAD`, plus the release programs of publish-programs.mjs in bin/),
// <runtime>/current -> <sha> (junction), <runtime>/previous (the sha it left), <runtime>/cache (the shared query cache,
// linked in as <sha>/.cache), <runtime>/cargo-target (the programs' reused build folder), node_modules linked from the
// repo when present. `current` moves only after the export is complete, holds every program and passes publish-wiring.mjs.
// Once `current` moved, the hook service of that copy takes over from a running one (publish-service.mjs); exit 1 when it could not.

import { mkdirSync, existsSync, readdirSync, readFileSync, rmSync, renameSync, realpathSync, statSync, writeFileSync, copyFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync, spawnSync } from 'node:child_process';
import { runtimeRoot as defaultRuntimeRoot } from './runtime-path.mjs';
import { isMain } from './is-main.mjs';
import { liveUsers } from './runtime-pin.mjs';
import { installedPlugin, publishCheck } from './plugin-drift.mjs';
import { heldRuntimes } from './runtime-holders.mjs';
import { referencedRuntimes } from './runtime-refs.mjs';
import { CHILD_OPTIONS, gitOrThrow, stopProcessesUnder, sweepScratch, withPublishLock } from './runtime-publish-guard.mjs';
import { claimFollowup, finishFollowup, followupFiles, readFollowup } from './publish-followup.mjs';
import { followupSuite } from './publish-suite.mjs';
import { link, pointCurrent } from './publish-link.mjs';
import { buildPrograms, missingPrograms } from './publish-programs.mjs';
import { writeAgentDates } from './publish-agent-dates.mjs';
import { report, tellService } from './publish-service.mjs';
import { wiringFaults } from './publish-wiring.mjs';

const PUBLISH_SCRIPT = 'publish:runtime';
const BACK_SCRIPT = 'publish:back';
const PREVIOUS = 'previous';
const BUILD_TARGET = 'cargo-target';
const DEFAULT_KEEP = 3;
const DEFAULT_GRACE_HOURS = 72;
const MS_PER_S = 1000;
const MS_PER_HOUR = 3600 * MS_PER_S;
const SHA_DIR = /^[0-9a-f]{7,40}$/;
const ARCHIVE_MAX_BYTES = 1 << 30;
const SCRATCH_RM_RETRIES = 10;
const SCRATCH_RM_DELAY_MS = 300;

/** The real directory `<runtimeRoot>/current` points at, or '' when nothing is published. */
export function currentRuntime(runtimeRoot) {
  try { return realpathSync(join(runtimeRoot, 'current')); } catch { return ''; }
}

function exportHead(repo, dest, ref = 'HEAD') {
  const tar = execFileSync('git', ['-C', repo, 'archive', '--format=tar', ref], { maxBuffer: ARCHIVE_MAX_BYTES, ...CHILD_OPTIONS });
  mkdirSync(dest, { recursive: true });
  // -m: files take the time of extraction, so cargo never takes an older commit's source for already built.
  const r = spawnSync('tar', ['-x', '-m'], { cwd: dest, input: tar, ...CHILD_OPTIONS });
  if (r.status !== 0) throw new Error(`tar extract failed: ${r.stderr}`);
}

/** The sha `current` left at its last move, or '' when none is recorded. */
export function previousRuntime(runtimeRoot) {
  try { return readFileSync(join(runtimeRoot, PREVIOUS), 'utf8').trim(); } catch { return ''; }
}

function repointCurrent(runtimeRoot, sha) {
  const left = basename(currentRuntime(runtimeRoot));
  pointCurrent(runtimeRoot, sha);
  if (left && left !== sha) writeFileSync(join(runtimeRoot, PREVIOUS), `${left}\n`);
}

// A copy survives when it is current, the one `current` left (unless `keep` is 1), one of the newest `keep`, younger than
// `graceHours` (a session started inside it keeps calling its scripts by path), pinned or lock-held by a daemon
// (KIT-T486), or named on a live process's command line.
function prune(runtimeRoot, { keep, currentSha, projects, graceHours, lines }) {
  const held = heldRuntimes(runtimeRoot, projects ? { projects } : {});
  const named = referencedRuntimes(runtimeRoot, lines);
  const dirs = readdirSync(runtimeRoot).filter((n) => SHA_DIR.test(n))
    .map((n) => ({ n, t: statSync(join(runtimeRoot, n)).mtimeMs })).sort((a, b) => b.t - a.t);
  const graceStart = Date.now() - graceHours * MS_PER_HOUR;
  const back = keep > 1 ? previousRuntime(runtimeRoot) : '';
  for (const { n, t } of dirs.slice(keep)) {
    if (n === currentSha || n === back || t > graceStart || held.has(n) || named.has(n) || liveUsers(join(runtimeRoot, n)).length) continue;
    rmSync(join(runtimeRoot, n), { recursive: true, force: true });
  }
}

// Tests expect a git checkout: the export becomes a one-commit repo (never the real history). The commit reuses the
// source repo's tree through an alternate object store, so it writes one commit object instead of one loose object per
// file (`git add -A` took 48 s on the Windows dev drive, 3 s elsewhere).
function initGit(dir, sha, repo, ref) {
  gitOrThrow(dir, ['init', '-q', '-b', 'main']);
  const objects = gitOrThrow(repo, ['rev-parse', '--path-format=absolute', '--git-path', 'objects']).trim();
  writeFileSync(join(dir, '.git', 'objects', 'info', 'alternates'), `${objects}\n`);
  const tree = gitOrThrow(repo, ['rev-parse', `${ref}^{tree}`]).trim();
  const commit = gitOrThrow(dir, ['commit-tree', tree, '-m', `export of ${sha}`]).trim();
  gitOrThrow(dir, ['update-ref', 'refs/heads/main', commit]);
  gitOrThrow(dir, ['read-tree', 'HEAD']);
}

// The repo's installed dependencies (root and each first-level package such as server/), linked into an export.
function linkModules(repo, dest) {
  for (const sub of ['', ...readdirSync(repo, { withFileTypes: true }).filter((d) => d.isDirectory() && existsSync(join(repo, d.name, 'package.json'))).map((d) => d.name)]) {
    if (existsSync(join(repo, sub, 'node_modules')) && existsSync(join(dest, sub))) link(join(repo, sub, 'node_modules'), join(dest, sub, 'node_modules'));
  }
}

/** Export HEAD into a scratch dir beside the repo: outside the OS temp dir and any git tree, as the suite expects (own empty cache), run `verify(dir)` there, then delete it; a throw aborts the publish (KIT-T510). */
function verifyHead(repo, runtimeRoot, sha, verify, ref = 'HEAD') {
  const parent = dirname(resolve(repo));
  const scratch = join(parent, `.kit-verify-${sha}-${process.pid}`);
  const laps = [];
  const lap = (name, fn) => {
    const started = Date.now();
    try { return fn(); } finally { laps.push(`${name} ${((Date.now() - started) / MS_PER_S).toFixed(1)}s`); }
  };
  lap('sweep', () => sweepScratch(parent));
  try {
    lap('export', () => { exportHead(repo, scratch, ref); initGit(scratch, sha, repo, ref); linkModules(repo, scratch); });
    lap('suite', () => verify(scratch));
  } finally {
    lap('stop', () => stopProcessesUnder(scratch));
    lap('remove', () => rmSync(scratch, { recursive: true, force: true, maxRetries: SCRATCH_RM_RETRIES, retryDelay: SCRATCH_RM_DELAY_MS }));
    lap('sweep', () => sweepScratch(parent));
    process.stderr.write(`runtime-publish phases: ${laps.join(', ')}\n`);
  }
}

/** Export HEAD of `repo` and repoint `current`; `verify(dir)` tests the exported HEAD first, never the working tree. Throws before touching `current` if either fails. */
export function publishRuntime({ runtimeRoot = defaultRuntimeRoot(), ...options }) {
  return withPublishLock(runtimeRoot, () => publishLocked({ runtimeRoot, ...options }));
}

function refuseUnwired(tree) {
  const faults = wiringFaults(tree);
  if (faults.length) throw new Error(`not published, \`current\` is unchanged.\n  - ${faults.join('\n  - ')}`);
}

const load = createRequire(import.meta.url);

/** The program list `tree` itself carries, so an uncommitted edit beside this file decides nothing (KIT-T2507); this file's own for a tree with none. */
function programsOf(tree) {
  const own = join(tree, 'scripts', 'publish-programs.mjs');
  return existsSync(own) ? load(own) : { buildPrograms, missingPrograms };
}

// Builds in a fresh export and puts the whole copy at `dir`, or only the programs an existing `dir` lacks.
function sealCopy({ repo, runtimeRoot, dir, sha, build, targetDir }) {
  const staging = join(runtimeRoot, `.staging-${sha}-${process.pid}`);
  try {
    exportHead(repo, staging);
    writeAgentDates(repo, staging);
    const programs = programsOf(staging);
    (build ?? programs.buildPrograms)(staging, { targetDir });
    const missing = programs.missingPrograms(staging);
    if (missing.length) throw new Error(`not published, \`current\` is unchanged: the build left out ${missing.join(', ')}`);
    refuseUnwired(staging);
    if (existsSync(dir)) {
      mkdirSync(join(dir, 'bin'), { recursive: true });
      for (const file of programs.missingPrograms(dir)) copyFileSync(join(staging, 'bin', file), join(dir, 'bin', file));
      return;
    }
    mkdirSync(join(runtimeRoot, 'cache'), { recursive: true });
    link(join(runtimeRoot, 'cache'), join(staging, '.cache'));
    linkModules(repo, staging);
    renameSync(staging, dir);
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
}

function publishLocked({ repo, runtimeRoot, keep = DEFAULT_KEEP, graceHours = DEFAULT_GRACE_HOURS, projects, verify, lines, build, targetDir = join(runtimeRoot, BUILD_TARGET) }) {
  const sha = execFileSync('git', ['-C', repo, 'rev-parse', '--short', 'HEAD'], { encoding: 'utf8', ...CHILD_OPTIONS }).trim();
  mkdirSync(runtimeRoot, { recursive: true });
  const dir = join(runtimeRoot, sha);
  if (verify) verifyHead(repo, runtimeRoot, sha, verify);
  if (!existsSync(dir) || programsOf(dir).missingPrograms(dir).length) sealCopy({ repo, runtimeRoot, dir, sha, build, targetDir });
  refuseUnwired(dir); // a copy sealed earlier is judged again
  repointCurrent(runtimeRoot, sha);
  prune(runtimeRoot, { keep, currentSha: sha, projects, graceHours, lines });
  return { sha, dir, current: join(runtimeRoot, 'current') };
}

/** Repoints `current` at the copy it left last; a second call returns. Throws, `current` unmoved, when there is none. */
export function goBack(runtimeRoot = defaultRuntimeRoot()) {
  return withPublishLock(runtimeRoot, () => {
    const sha = previousRuntime(runtimeRoot);
    if (!sha || !existsSync(join(runtimeRoot, sha))) throw new Error(`no earlier published copy to go back to (${sha || 'none recorded'}); \`current\` is unchanged`);
    repointCurrent(runtimeRoot, sha);
    return { sha, current: join(runtimeRoot, 'current') };
  });
}

const SELF = fileURLToPath(import.meta.url);

/** The machine's service serves its own runtime folder, never one named by `--runtime`. */
const tell = (runtimeRoot, current) => { if (resolve(runtimeRoot) === resolve(defaultRuntimeRoot())) report(tellService(current)); };

// A publish moves the runtime and runs no tests (KIT-D162): the machine is shared, so a commit or publish never waits on
// a test run. `--followup` stays as an explicit, maintainer-started test run of an export.
function publishMain(repo, runtimeRoot, keep) {
  const r = guardedPublish({ repo, runtimeRoot, keep, installed: installedPlugin() });
  process.stdout.write(`runtime: ${r.sha} -> ${r.current}\nrun kit scripts from ${r.current}/scripts/ (q.mjs, t.mjs, cap.mjs)\n`);
  tell(runtimeRoot, r.current);
}

/** Publish unless the plugin cache would keep stale agent/skill/command text or the manifests disagree on the version: then throw before `current` moves (KIT-T1071). */
export function guardedPublish({ installed, ...options }) {
  const { refuse, warn } = publishCheck({ repo: options.repo, installed });
  for (const w of warn) process.stderr.write(`runtime-publish: ${w}\n`);
  if (refuse.length) throw new Error(`refusing to publish; \`current\` is unchanged.\n  - ${refuse.join('\n  - ')}`);
  return publishRuntime(options);
}

// Runs the recorded remainder (the failed files of the last attempt, else all) on an export of `ref` and records the outcome.
function followupMain(repo, runtimeRoot, ref) {
  const record = readFollowup(runtimeRoot);
  if (!record) throw new Error('no publish follow-up is recorded');
  claimFollowup(runtimeRoot, process.pid);
  const sha = ref || gitOrThrow(repo, ['rev-parse', '--short', 'HEAD']).trim();
  let failed = [];
  verifyHead(repo, runtimeRoot, sha, (dir) => { failed = followupSuite(dir, followupFiles(record)); }, ref || 'HEAD');
  finishFollowup(runtimeRoot, { failed });
  process.stdout.write(failed.length ? `follow-up FAILED: ${failed.join(', ')}\n` : `follow-up passed: ${followupFiles(record).length} file(s)\n`);
  if (failed.length) process.exitCode = 1;
}

if (isMain(import.meta.url)) {
  const arg = (flag) => { const i = process.argv.indexOf(flag); return i === -1 ? undefined : process.argv[i + 1]; };
  const repo = resolve(dirname(SELF), '..');
  const runtimeRoot = arg('--runtime') || defaultRuntimeRoot();
  const followup = process.argv.includes('--followup');
  const back = process.argv.includes('--back');
  const [script, does] = back ? [BACK_SCRIPT, 'returns `current` to the copy it left'] : [PUBLISH_SCRIPT, 'exports the committed HEAD and moves `current`'];
  if (!followup && process.env.npm_lifecycle_event !== script) {
    process.stderr.write(`runtime-publish: refusing - run \`npm run ${script}\`, which ${does}.\n`);
    process.exit(1);
  }
  try {
    if (back) {
      const r = goBack(runtimeRoot);
      process.stdout.write(`runtime: back to ${r.sha} -> ${r.current}\n`);
      tell(runtimeRoot, r.current);
    } else if (followup) followupMain(repo, runtimeRoot, arg('--followup')?.startsWith('--') ? undefined : arg('--followup'));
    else publishMain(repo, runtimeRoot, Number(arg('--keep')) || DEFAULT_KEEP);
  } catch (e) {
    process.stderr.write(`runtime-publish: ${e.message}\n`);
    process.exit(1);
  }
}
