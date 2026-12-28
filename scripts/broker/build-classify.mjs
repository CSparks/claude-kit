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
//   namedSub(tool, args, cwd) -> the subcommand of the tool that `args` name, short names written out, '' for a project alias
//   shownArgs(args, sub) -> the arguments as a hold shows them, with nothing secret in them; `sub` from namedSub. What a program
//     is given is a count of words, and so is all behind an alias or a subcommand not known here. The same rule as
//     `command_text` in rust/crates/kit-broker/src/slots/command_text.rs, whose test compares the two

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

// The subcommands whose words behind `--` are test filters, and the others a hold shows whole.
const FILTERED = new Set(['test', 'bench', 'nextest', 'cargo-nextest']);
const SHOWN = new Set(['build', 'check', 'clippy', 'run', 'ndk', 'cargo-ndk', 'doc', 'install', 'fix', 'rustc', 'rustdoc', 'clean']);
// The options cargo takes alone ahead of its subcommand, and those of `cargo run`, with a value in the next word and alone.
const GLOBAL_ALONE = new Set(['--locked', '--offline', '--frozen', '--verbose', '--quiet']);
const RUN_VALUE = new Set(['-p', '--package', '--bin', '--example', '-F', '--features', '-j', '--jobs', '--profile', '--target', '--target-dir', '--message-format', '--lockfile-path']);
const RUN_ALONE = new Set(['-r', '--release', '--all-features', '--no-default-features', '--keep-going', '--ignore-rust-version']);
const SHORT_ALONE = /^-(?:[vq]+|j[0-9]+|[ZC].+)$/;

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

export function namedSub(tool, args, cwd) {
  if (tool !== 'cargo') return tool;
  const typed = subcommand(args);
  return aliasOf(`cargo ${typed}`, cwd) ? '' : BUILTIN_ALIASES[typed] || typed;
}

// How many words cargo reads as the option `word`, its value included; 0 when it is no option known here.
function optionWords(word, isRun) {
  const takesValue = (name) => FLAGS_WITH_VALUE.has(name) || (isRun && RUN_VALUE.has(name));
  if (word.startsWith('--') && word.includes('=') && takesValue(word.slice(0, word.indexOf('=')))) return 1;
  if (takesValue(word)) return 2;
  return GLOBAL_ALONE.has(word) || (isRun && RUN_ALONE.has(word)) || SHORT_ALONE.test(word) ? 1 : 0;
}

// Where the subcommand stands, -1 behind an option not known here.
function subcommandAt(args) {
  let at = 0;
  while (at < args.length && /^[+-]/.test(args[at])) {
    const words = args[at].startsWith('+') ? 1 : optionWords(args[at], false);
    if (!words) return -1;
    at += words;
  }
  return at < args.length ? at : -1;
}

// Where the words of the program begin: behind `--`, and for a run at the first word that is neither an option of cargo nor its value.
function givenFrom(args, at, sub) {
  let next = at + 1;
  while (next < args.length) {
    if (args[next] === '--') return next + 1;
    const words = sub === 'run' ? optionWords(args[next], true) : 1;
    if (!words) return next;
    next += args[next + 1] === '--' ? 1 : words;
  }
  return args.length;
}

export function shownArgs(args, sub) {
  const at = subcommandAt(args);
  if (at < 0) return '';
  const known = FILTERED.has(sub) ? args.length : givenFrom(args, at, sub);
  const from = FILTERED.has(sub) || SHOWN.has(sub) ? known : at + 1;
  let isValue = false;
  const own = args.slice(from === at + 1 && !SHOWN.has(sub) && !FILTERED.has(sub) ? at : 0, from).map((arg) => {
    if (isValue) { isValue = false; return MASK; }
    isValue = arg.startsWith('-') && !/[=:]/.test(arg) && namesASecret(arg);
    return masked(arg);
  });
  return [...own, ...(from < args.length ? [`<${args.length - from} words>`] : [])].join(' ');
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
