// shell-invocation.mjs — what a shell word's arguments ask the shell to run (KIT-T2119).
//
//   shellInvocation(words) -> { inline, stdin, script, broken }   `words` the arguments after bash, sh, zsh, dash or ksh, unquoted
//     inline  `-c` stands among the options: the first operand is a command string, never a script file
//     stdin   `-s` stands among the options: the shell reads its commands from standard input
//     script  the first operand after the options (the word after `--` or `-` too); null when none
//     broken  an option the scan cannot place, or one that wants a value and has none: no script can be named
//
// Options end at the first word that is no option, or at `--` or `-`. `-o NAME` and `-O NAME` (also inside a cluster such as `-eo`),
// `--rcfile FILE` and `--init-file FILE` take the next word; `-c` and `-s` count only before the script.

const LONG_WITH_VALUE = new Set(['--rcfile', '--init-file']);
const LONG_OPTION = /^--[\w-]+(?:=.*)?$/;
const SHORT_CLUSTER = /^([-+])([A-Za-z]+)$/;
const VALUE_LETTER = /[oO]/;
const ENDS_OPTIONS = new Set(['--', '-']);

export function shellInvocation(words) {
  const found = { inline: false, stdin: false, script: null, broken: false };
  let at = 0;
  while (at < words.length) {
    const word = words[at];
    if (ENDS_OPTIONS.has(word)) { at += 1; break; }
    if (LONG_WITH_VALUE.has(word)) { at += 2; continue; }
    if (LONG_OPTION.test(word)) { at += 1; continue; }
    const cluster = SHORT_CLUSTER.exec(word);
    if (cluster) {
      const [, sign, letters] = cluster;
      if (sign === '-' && letters.includes('c')) found.inline = true;
      if (sign === '-' && letters.includes('s')) found.stdin = true;
      at += 1 + [...letters].filter((letter) => VALUE_LETTER.test(letter)).length;
      continue;
    }
    if (/^[-+]/.test(word)) { found.broken = true; return found; }
    break;
  }
  if (at > words.length) found.broken = true;
  found.script = words[at] ?? null;
  return found;
}
