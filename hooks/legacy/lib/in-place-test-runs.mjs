// in-place-test-runs.mjs — the CMake test programs a shell command starts from where the build put them (KIT-T1802).
//
//   inPlaceTestRuns(command, { cwd, shell }) -> [{ word, exe, args }]
//     word: the command word as typed; exe: its absolute path; args: the words after it, as typed.
//
// A run is a segment whose command word (after env assignments and loop or `time`-style words) names a test program
// (cmake-test-exe.mjs). The quoted command of `builds --run`, `bash -c` and `eval` is read as a command of its own. A call
// that only lists tests or prints help or the version starts no run and is skipped.

import { resolve } from 'node:path';
import { cmakeTestExe } from './cmake-test-exe.mjs';
import { runnerTexts } from '../../lib/runner-texts.mjs';
import { commandCwd } from '../../lib/shell-cwd.mjs';
import { dequoted, segments, shellTokens, toPath } from '../../lib/shell-segments.mjs';

const WRAP_DEPTH = 4;
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const PREFIX_WORD = /^(?:do|then|else|elif|while|until|if|!|\{|\(|time|sudo|command|exec|nohup|env)$/i;
const LISTS_ONLY = /^(?:--list-[\w-]+|--gtest_list_tests|--help|--version|-h|-\?)$/;
const PATH_WORD = /[\\/]|\.exe$/i;

export function inPlaceTestRuns(command, { cwd = process.cwd(), shell = '' } = {}, depth = 0) {
  const found = [];
  const parts = segments(String(command || ''), { shell });
  parts.forEach(({ text }, at) => {
    const words = shellTokens(text);
    let lead = 0;
    while (lead < words.length && (ENV_ASSIGN.test(words[lead]) || PREFIX_WORD.test(words[lead]))) lead++;
    if (lead >= words.length) return;
    const here = commandCwd(String(command), cwd, { upto: at, shell });
    const name = dequoted(words[lead]).replace(/\\/g, '/').split('/').pop();
    const nested = depth < WRAP_DEPTH ? runnerTexts(name.replace(/\.exe$/i, ''), words.slice(lead + 1), { shell }) : [];
    for (const inner of nested) found.push(...inPlaceTestRuns(inner.text, { cwd: here, shell: inner.shell }, depth + 1));
    const word = dequoted(words[lead]);
    if (!PATH_WORD.test(word)) return;
    const test = cmakeTestExe(resolve(here, toPath(word)));
    const args = words.slice(lead + 1);
    if (test && !args.some((a) => LISTS_ONLY.test(dequoted(a)))) found.push({ word, exe: test.exe, args });
  });
  return found;
}
