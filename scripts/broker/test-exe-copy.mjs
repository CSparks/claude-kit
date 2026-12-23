#!/usr/bin/env node
// test-exe-copy.mjs — cargo's target runner for a held `cargo test` or `cargo run` on Windows (KIT-T1677, KIT-T1709). Windows keeps a
// running exe's file locked, so a long test run or probe would block every other writer's relink of the same target (LNK1104).
// Cargo calls this with the built binary and its arguments, in the binary's own working directory and environment; it runs a copy beside the
// binary (same folder: the same DLLs and exe-relative paths) under a per-run name, so the built file is free at once, and
// exits with the copy's exit code. The copy is deleted when it ends; copies a killed run left behind are deleted on the next
// run, a copy still running is skipped. A `cargo run` names in PROGRAM_PRIORITY_ENV the CPU priority its program gets in
// place of the build's lowered one (KIT-T2214).
// The same command runs a CMake test program by hand: test-exe-in-place-gate.mjs refuses the in-place start and prints it (KIT-T1802).
//
//   node test-exe-copy.mjs <test binary> [args...]
//   copyName(exe, tag) -> the per-run copy path beside `exe`
//   withCopyRunner(args, { cwd, env, platform, home }) -> `args` with this file set as cargo's runner for Windows targets, or
//     `args` unchanged: off Windows, and wherever another runner may be configured (a CARGO_TARGET_*_RUNNER variable, a
//     `runner` in the arguments or in a cargo config file of `cwd`, its parents or CARGO_HOME) or a path would need quoting
//
// The runner is a run-time setting: it changes no fingerprint, so nothing is rebuilt, and cargo still prints its own
// `Running <target> (<binary>)` lines, runs the binaries in its order and returns its exit code.

import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { setPriority } from 'node:os';
import { basename, dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../is-main.mjs';

/** The cargo subcommands that start a built binary: the runner applies to each. */
export const COPY_RUNNER_SUBS = new Set(['test', 'run']);
export const PROGRAM_PRIORITY_ENV = 'CLAUDE_KIT_RUN_PRIORITY';
const COPY_MARK = '.kitrun-';
const EXIT_NOT_STARTED = 126;
const EXIT_SIGNALLED = 101;
const SELF = fileURLToPath(import.meta.url);
const RUNNER_ENV = /^CARGO_TARGET_.+_RUNNER$/i;
const RUNNER_KEY = /^\s*runner\s*=|\brunner\b/m;
const CONFIG_FILES = ['config.toml', 'config'];
const QUOTE = /'/;

function configuredRunner(cwd, home) {
  const dirs = [];
  for (let dir = resolve(cwd); ; dir = dirname(dir)) {
    dirs.push(join(dir, '.cargo'));
    if (dirname(dir) === dir) break;
  }
  dirs.push(home);
  return dirs.some((dir) => CONFIG_FILES.some((name) => {
    const file = join(dir, name);
    try { return existsSync(file) && RUNNER_KEY.test(readFileSync(file, 'utf8')); } catch { return true; }
  }));
}

export function withCopyRunner(args, { cwd = process.cwd(), env = process.env, platform = process.platform, home = env.CARGO_HOME || join(homedir(), '.cargo') } = {}) {
  if (platform !== 'win32') return args;
  if (Object.keys(env).some((k) => RUNNER_ENV.test(k)) || args.some((a) => /runner/i.test(a))) return args;
  const node = process.execPath.replace(/\\/g, '/');
  const self = SELF.replace(/\\/g, '/');
  if (QUOTE.test(node) || QUOTE.test(self) || configuredRunner(cwd, home)) return args;
  const lead = args.findIndex((a) => !a.startsWith('+'));
  const at = lead < 0 ? args.length : lead;
  return [...args.slice(0, at), '--config', `target.'cfg(windows)'.runner=['${node}','${self}']`, ...args.slice(at)];
}

/** The image name of a running process with the exe's own name restored: `probe.kitrun-7-x.exe` -> `probe`. */
export const builtName = (image) => String(image).replace(/\.exe$/i, '').replace(new RegExp(`${COPY_MARK.replace('.', '\\.')}.*$`), '');

export const copyName =(exe, tag) => join(dirname(exe), `${basename(exe, extname(exe))}${COPY_MARK}${tag}${extname(exe)}`);

function sweepStaleCopies(dir) {
  let names = [];
  try { names = readdirSync(dir); } catch { return; }
  for (const name of names) {
    if (!name.includes(COPY_MARK)) continue;
    try { rmSync(join(dir, name), { force: true }); } catch { /* still running under another run */ }
  }
}

// Takes this process to the handed-down priority before the program starts, so the program is born at it.
function takeProgramPriority(env = process.env) {
  const handed = env[PROGRAM_PRIORITY_ENV];
  delete env[PROGRAM_PRIORITY_ENV];
  if (handed === undefined) return;
  try { setPriority(0, Number(handed)); } catch { /* priority is a courtesy */ }
}

function runCopy(exe, args) {
  takeProgramPriority();
  sweepStaleCopies(dirname(exe));
  const copy = copyName(exe, `${process.pid}-${Date.now().toString(36)}`);
  try {
    copyFileSync(exe, copy);
  } catch {
    return runChild(exe, args, null);
  }
  return runChild(copy, args, copy);
}

function runChild(file, args, cleanup) {
  return new Promise((done) => {
    const child = spawn(file, args, { stdio: 'inherit' });
    for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => child.kill(sig));
    const end = (code) => {
      if (cleanup) { try { rmSync(cleanup, { force: true }); } catch { /* swept next run */ } }
      done(code);
    };
    child.on('error', () => end(EXIT_NOT_STARTED));
    child.on('exit', (code, signal) => end(code ?? (signal ? EXIT_SIGNALLED : 0)));
  });
}

if (isMain(import.meta.url)) {
  const [exe, ...args] = process.argv.slice(2);
  process.exitCode = exe ? await runCopy(exe, args) : EXIT_NOT_STARTED;
}
