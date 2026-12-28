// build-classify.mjs — does a tool invocation compile, and does it run a program afterwards (KIT-D135)?
//
//   classify(tool, args, cwd) -> { gated, runs, tests, sub }
//     tool   'cargo' | 'cargo-nextest' | 'cargo-ndk'   (the extension point for other build tools: add a case)
//     gated  the invocation compiles, so it takes cores from the machine build budget
//     runs   it starts the built program (`cargo run` and aliases of it): the hold ends when the program starts
//     tests  it has a run phase after compiling (test, bench, run, nextest): only these holds may enter the `running` phase
// A project alias (`.cargo/config.toml` [alias]) is expanded first, so `cargo t` and `cargo editor` are judged as
// what they run.
//
//   shownArgs(args) -> the arguments as a hold shows them, with nothing secret in them; the same rule as `command_text` in
//     rust/crates/kit-broker/src/slots/command_text.rs, whose test compares the two

import { GATED_SUBS } from './cargo-subs.mjs';
import { aliasOf } from './alias.mjs';

const BUILTIN_ALIASES = { b: 'build', c: 'check', t: 'test', r: 'run', d: 'doc' };
const FLAGS_WITH_VALUE = new Set(['--config', '-Z', '-C', '--color', '--manifest-path']);
const INFO_ONLY = new Set(['--version', '-V', '--help', '-h', 'help', 'version']);
const MAX_ALIAS_DEPTH = 5;

function subcommand(args) {
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a.startsWith('+')) continue;
    if (FLAGS_WITH_VALUE.has(a)) { i++; continue; }
    if (!a.startsWith('-')) return a;
  }
  return '';
}

function expand(sub, cwd) {
  let name = sub;
  for (let depth = 0; depth < MAX_ALIAS_DEPTH; depth++) {
    const alias = aliasOf(`cargo ${name}`, cwd);
    const next = alias ? subcommand(alias) : BUILTIN_ALIASES[name];
    if (!next || next === name) return name;
    name = next;
  }
  return name;
}

const MASK = '***';
const NAMED = /([A-Za-z0-9_.-]+)["'\s]*([=:])/g;
const SECRET_PART = /token|secret|password|passwd|passphrase|credential|authoriz/;
const SECRET_WORD = /^(auth|pass|pwd|pat|bearer|cookies?)$|keys?$/;
const URL_USER = /(:\/\/)[^\s"'<>]*@/g;
const TOKEN = /\b(?:(?:gh[pousr]_|github_pat_|glpat-|sk-|xox[abprs]-|eyJ)[A-Za-z0-9_-]{16,}|cio[A-Za-z0-9]{32}|AKIA[A-Z0-9]{16})/g;

const namesASecret = (name) => SECRET_PART.test(name.toLowerCase()) || name.toLowerCase().split(/[-_.]/).some((word) => SECRET_WORD.test(word));
const withoutPlainSecrets = (text) => text.replace(URL_USER, `$1${MASK}@`).replace(TOKEN, MASK);

function masked(arg) {
  for (const found of arg.matchAll(NAMED)) {
    const end = found.index + found[0].length;
    const isPath = found[2] === ':' && arg[end] === ':';
    if (!isPath && namesASecret(found[1])) return withoutPlainSecrets(arg.slice(0, end)) + MASK;
  }
  return withoutPlainSecrets(arg);
}

export function shownArgs(args) {
  const isBare = (arg) => !/^-|[=:]/.test(arg) && !(arg && Number.isFinite(Number(arg)));
  const sub = args.find((arg) => !/^[-+]/.test(arg));
  const from = { login: args.indexOf(sub) + 1, run: args.indexOf('--') + 1, r: args.indexOf('--') + 1 }[sub] || args.length;
  let isValue = false;
  return args.map((arg, at) => {
    if (isValue || (at >= from && isBare(arg))) { isValue = false; return MASK; }
    isValue = arg.startsWith('-') && !/[=:]/.test(arg) && namesASecret(arg);
    return masked(arg);
  }).join(' ');
}

const TESTING_SUBS = new Set(['test', 'bench', 'run', 'cargo-nextest']);

export function classify(tool, args, cwd = process.cwd()) {
  if (args.some((a) => INFO_ONLY.has(a))) return { gated: false, runs: false, tests: false, sub: '' };
  if (tool === 'cargo') {
    const sub = expand(subcommand(args), cwd);
    return { gated: GATED_SUBS.has(sub), runs: sub === 'run', tests: TESTING_SUBS.has(sub), sub };
  }
  return { gated: tool === 'cargo-nextest' || tool === 'cargo-ndk', runs: false, tests: TESTING_SUBS.has(tool), sub: tool };
}
