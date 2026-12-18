// args.mjs — the command line of land-patch (KIT-T2069) and the include patterns it takes.
//
//   parseLandPatchArgs(argv, cwd) -> { patch, includes, untrackedFrom, dryRun }
//     patch          the first word, absolute
//     includes       the words after --include (or --include=<p>) up to the next option, at least one: a path or a pattern of
//                    `*` and `?` (`*` crosses `/`, as in git apply --include); a trailing `/` means everything below it
//     untrackedFrom  --untracked-from <dir>, absolute, or ''
//   includeMatcher(includes) -> (repoPath) => boolean   the match git apply --include makes
//   Throws an Error naming the fault: an unknown option, a missing value or patch, no include, an include that is absolute,
//   climbs with `..`, starts with `-`, or uses a bracket or brace class.

import { resolve } from 'node:path';

export const USAGE = 'usage: land-patch <patch> --include <pattern> [<pattern> ...] [--untracked-from <dir>] [--dry-run]';
const KNOWN = new Set(['--include', '--untracked-from', '--dry-run']);
const ABSOLUTE = /^(?:[A-Za-z]:|\/|\\)/;
const CLASS_CHARS = /[[\]{}]/;
const REGEX_SPECIAL = /[.+^$()|\\]/g;

function normalised(raw) {
  const pattern = String(raw).replace(/\\/g, '/').replace(/\/+$/, (slashes) => (slashes ? '/*' : ''));
  if (!pattern || ABSOLUTE.test(pattern)) throw new Error(`include ${JSON.stringify(raw)} must be a path relative to the checkout root`);
  if (pattern.startsWith('-')) throw new Error(`include ${JSON.stringify(raw)} must not start with -`);
  if (pattern.split('/').includes('..')) throw new Error(`include ${JSON.stringify(raw)} must not climb with ..`);
  if (CLASS_CHARS.test(pattern)) throw new Error(`include ${JSON.stringify(raw)}: only * and ? are patterns here`);
  return pattern;
}

export function parseLandPatchArgs(argv, cwd = process.cwd()) {
  const out = { patch: '', includes: [], untrackedFrom: '', dryRun: false };
  const words = [...argv];
  let patchWord = '';
  while (words.length) {
    const word = words.shift();
    if (!word.startsWith('--')) {
      if (patchWord) throw new Error(`a second word ${JSON.stringify(word)} outside --include; ${USAGE}`);
      patchWord = word;
      continue;
    }
    const [flag, ...inline] = word.split('=');
    const value = inline.join('=');
    if (!KNOWN.has(flag)) throw new Error(`unknown option ${flag}; ${USAGE}`);
    if (flag === '--dry-run') out.dryRun = true;
    else if (flag === '--untracked-from') {
      const dir = inline.length ? value : words.shift();
      if (!dir || dir.startsWith('--')) throw new Error(`--untracked-from needs a folder; ${USAGE}`);
      out.untrackedFrom = resolve(cwd, dir);
    } else {
      if (inline.length) out.includes.push(normalised(value));
      while (words.length && !words[0].startsWith('--')) out.includes.push(normalised(words.shift()));
    }
  }
  if (!patchWord) throw new Error(`no patch named; ${USAGE}`);
  if (!out.includes.length) throw new Error(`no --include pattern: land-patch lands only the paths it is told to; ${USAGE}`);
  out.patch = resolve(cwd, patchWord);
  return out;
}

const regexOf = (pattern) => new RegExp(`^${pattern.replace(REGEX_SPECIAL, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.')}$`);

export function includeMatcher(includes) {
  const expressions = includes.map(regexOf);
  return (path) => expressions.some((e) => e.test(String(path).replace(/\\/g, '/')));
}
