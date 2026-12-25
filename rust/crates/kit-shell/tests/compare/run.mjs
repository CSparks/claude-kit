// The JavaScript side of the comparison: `node run.mjs <share> <out file>` answers every case with each function of
// <share>.mjs, in this one process. Line 1 of the output is the counts; each further line is { input, outputs }.
// The case strings are data and are never run.

import { closeSync, openSync, readdirSync, readFileSync, writeSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { LEGACY_HOOKS, hookFile } from '../../../../../hooks/legacy/lib/hook-file.mjs';
import { literals } from './strings.mjs';

const here = import.meta.dirname;
const repo = path.resolve(here, '../../../../..');
const [share, outFile] = process.argv.slice(2);
// The test files of the gates that read a shell command.
const SHELL_TEST = /shell|source|query|git|heredoc|delete|inert|copy|touch|patch|move-lines|search|hand-write|branch|install|ssh|builds-run/;
const SHELL_LIKE = /[ ;|&<>$`'"()\n\\@{}]/;
const MAX_CASE = 4000;

const { default: functions, keep = () => true } = await import(pathToFileURL(path.join(here, `${share}.mjs`)).href);

const cases = new Set();
let templates = 0;
let lone = 0;
let files = 0;
const add = (text) => {
  if (text.length > MAX_CASE || !SHELL_LIKE.test(text) || !keep(text)) return;
  if (!text.isWellFormed()) lone++;
  else cases.add(text);
};
for (const name of [path.join(repo, 'hooks'), LEGACY_HOOKS].flatMap((dir) => readdirSync(dir)).filter((n) => n.endsWith('.test.mjs')).sort()) {
  if (!process.env.KIT_COMPARE_ALL && !SHELL_TEST.test(name)) continue;
  // `KIT_COMPARE_HALF` (0 or 1) takes every other file, for a corpus too large for one run.
  const half = process.env.KIT_COMPARE_HALF;
  if (half !== undefined && files++ % 2 !== Number(half)) continue;
  const { found, skipped } = literals(readFileSync(hookFile(name), 'utf8'));
  templates += skipped;
  found.forEach(add);
}
for (const name of readdirSync(here).filter((n) => /^cases.*\.json$/.test(n))) {
  JSON.parse(readFileSync(path.join(here, name), 'utf8')).forEach(add);
}

// JSON.stringify drops what hangs on an array and escapes half a surrogate pair, which the Rust side cannot read.
const wellFormed = (_, value) => (typeof value === 'string' ? value.toWellFormed() : value);

const out = openSync(outFile, 'w');
writeSync(out, `${JSON.stringify({ cases: cases.size, templates, lone })}\n`);
for (const input of cases) {
  const outputs = {};
  for (const [name, fn] of Object.entries(functions)) {
    try {
      outputs[name] = fn(input, { repo }) ?? null;
    } catch (error) {
      outputs[name] = { threw: String(error?.constructor?.name) };
    }
  }
  writeSync(out, `${JSON.stringify({ input, outputs }, wellFormed)}\n`);
}
closeSync(out);
