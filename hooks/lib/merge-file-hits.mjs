// merge-file-hits.mjs — `git merge-file` rewrites its first file in place (KIT-T2116, KIT-T2119).
//
//   mergeFileHits(text, ctx) -> [hit] of the file a `git merge-file` call in a git-led segment rewrites; ctx = { hit, ambiguous }
//     [] for a call that is no merge-file, or sends the result to stdout (-p, --stdout) or to the object store (--object-id)
//     an ambiguous hit when no file operand can be named (none left after the valued options, or one a variable or a substitution supplies)
//
// The git global options that take a value (-C DIR, -c K=V, --git-dir DIR, --work-tree DIR, --namespace NAME, ...) are skipped spaced or
// joined; `-L LABEL` (also `-LLABEL`, up to three), `--diff-algorithm ALG` and `--marker-size N` never count as the file.

import { unreadHit } from './code-fed-hits.mjs';

const WORD = /"([^"]*)"|'([^']*)'|(\S+)/g;
const ENV_ASSIGNMENT = /^\w+=/;
const REDIRECT = /^\d*[<>]/;
const GIT_OPTIONS_WITH_VALUE = new Set(['-C', '-c', '--git-dir', '--work-tree', '--namespace', '--super-prefix', '--config-env', '--attr-source']);
const VALUED_LONG = new Set(['--diff-algorithm', '--marker-size']);
const SHORT_CLUSTER = /^-[A-Za-z]+$/;
const UNNAMEABLE = /[$`]/;
const SPAN_LENGTH = 80;
const SUBCOMMAND = 'merge-file';

const wordsOf = (text) => {
  const words = [...text.matchAll(WORD)].map((m) => m[1] ?? m[2] ?? m[3]);
  const cut = words.findIndex((w) => REDIRECT.test(w));
  return cut < 0 ? words : words.slice(0, cut);
};

/** The operands after the subcommand split into { files, stdout }: valued options skipped, `-p` and `--stdout` noted. */
function operandsOf(operands) {
  const files = [];
  let stdout = false;
  let objectId = false;
  for (let i = 0; i < operands.length; i += 1) {
    const word = operands[i];
    if (word === '--') { files.push(...operands.slice(i + 1)); break; }
    if (word === '--stdout') { stdout = true; continue; }
    if (word === '--object-id') { objectId = true; continue; }
    if (VALUED_LONG.has(word)) { i += 1; continue; }
    if (word.startsWith('--')) continue;
    if (!SHORT_CLUSTER.test(word)) { files.push(word); continue; }
    const letters = [...word.slice(1)];
    for (const [at, letter] of letters.entries()) {
      if (letter === 'p') stdout = true;
      if (letter !== 'L') continue;
      if (at === letters.length - 1) i += 1;
      break;
    }
  }
  return { files, stdout, objectId };
}

export function mergeFileHits(text, ctx) {
  const words = wordsOf(text);
  let at = 0;
  while (ENV_ASSIGNMENT.test(words[at] || '')) at += 1;
  if (!/^git$/i.test(words[at] || '')) return [];
  at += 1;
  while (at < words.length && words[at].startsWith('-')) at += GIT_OPTIONS_WITH_VALUE.has(words[at]) ? 2 : 1;
  if (words[at] !== SUBCOMMAND) return [];
  const operands = words.slice(at + 1);
  const { files, stdout, objectId } = operandsOf(operands);
  if (stdout || objectId) return [];
  const target = files[0] || '';
  if (!target || UNNAMEABLE.test(target)) {
    return [unreadHit(ctx.ambiguous, { reason: 'git merge-file with no file operand the scan can name', at: 0, span: text.slice(0, SPAN_LENGTH), trigger: 'git merge-file' })];
  }
  return [ctx.hit(target)].filter(Boolean);
}
