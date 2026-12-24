// source-shell-gate-grouped-discard (KIT-T2233): a git call inside a group, a subexpression or a nested group is judged as the
// same call without it, in both shells, with plain and with untrusted quoting. `(git status).Count` reads as `git status`.
// A group changes nothing for `git stash pop`, `apply`, `drop` and `clear`.
// Run: node hooks/source-shell-gate-grouped-discard.test.mjs

import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { discardHits, discardsBlind } from './lib/git-discards.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { segments } from './lib/shell-segments.mjs';

// Long runs built to make a backtracking or quadratic reading crawl, each ahead of a hard reset (KIT-T2245). They are judged
// in a child process of this file, so a reading that hangs fails its check instead of hanging the file.
const HOSTILE = {
  'closers and a stray character': (n) => `git status${')'.repeat(n)}x`,
  'closers and properties': (n) => `git status${').a'.repeat(n)}!`,
  'grouped closers': (n) => `(git status${')'.repeat(n)}x`,
  'opening braces': (n) => `git status ${'{'.repeat(n)}x`,
  'closers with a word after each': (n) => `git status${') a'.repeat(n)}`,
  'blocks with a word in each': (n) => `git status ${'{ a'.repeat(n)}`,
};
const TIMED = '--timed';
if (process.argv[2] === TIMED) {
  const command = `${HOSTILE[process.argv[3]](Number(process.argv[4]))}; git reset --hard`;
  const refused = ['powershell', 'bash'].every((shell) => shellSourceWrites(command, { shell }).length > 0) && discardsBlind(command);
  process.exit(refused ? 0 : 1);
}

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const SHELLS = ['powershell', 'bash'];
const hits = (command, shell) => shellSourceWrites(command, { shell });
const DISCARDS = ['git checkout -- src/a.rs', 'git restore src/a.rs', 'git reset --hard', 'git checkout HEAD -- src/a.rs', 'git clean -fd', 'git stash', 'git rm -f src/a.rs'];
const SHAPES = {
  'a group': (call) => `(${call}).Count`,
  'a nested group': (call) => `((${call})).Count`,
  'a subexpression in a string': (call) => `"n: $((${call}).Count)"`,
  'an assigned group': (call) => `$n = (${call}).Count`,
  'an array subexpression': (call) => `@(${call}).Count`,
  'a second group of the line': (call) => `(git status).Count -gt (${call}).Count`,
  'a group closing a list': (call) => `(cd sub; ${call}).Count`,
};

for (const shell of SHELLS) {
  for (const [shape, wrap] of Object.entries(SHAPES)) {
    for (const call of DISCARDS) check(`${shell} refused: ${call} in ${shape}`, hits(wrap(call), shell).length > 0, wrap(call));
  }
  for (const command of ['(git status).Count', '"n: $((git status --short).Count)"', '((git status)).Count', '(git stash list).Count', '(git checkout -b topic).Count', 'echo "(git reset --hard).Count"']) {
    check(`${shell} passes: ${command}`, hits(command, shell).length === 0, JSON.stringify(hits(command, shell)));
  }
  const named = hits('(git checkout -- src/a.rs).Count', shell);
  check(`${shell} the group names the file the bare call names, once`, named.length === hits('git checkout -- src/a.rs', shell).length && named[0]?.path === 'src/a.rs', JSON.stringify(named));
  for (const action of ['pop', 'apply', 'drop', 'clear']) {
    check(`${shell} unchanged: git stash ${action} in a group is refused`, hits(`(git stash ${action}).Count`, shell).length > 0);
    check(`${shell} unchanged: git stash ${action} counted through a pipe passes`, hits(`"n: $((git stash ${action} | Measure-Object).Count)"`, shell).length === 0);
  }
}
for (const call of ['git reset --hard', 'git restore src/a.rs', 'git checkout -- src/a.rs', 'git clean -fd']) {
  check(`untrusted quoting: ${call} in a group is a discard`, discardsBlind(`(${call}).Count`));
}
check('untrusted quoting: a grouped status is a read', !discardsBlind('(git status).Count'));

// A grouped status clears only itself (KIT-T2239): what follows its closer, and every other group, is still judged.
const BESIDE_STATUS = [
  'if (git status) { git reset --hard }',
  'if (git status) { git restore src/a.rs }',
  'if (git status) then git reset --hard; fi',
  '(git status).Count -gt (bash -c "git reset --hard").Count',
  '(git status).Count -gt (pwsh -Command "git reset --hard").Count',
  '(git status --short).Count -gt (bash -c "git reset --hard").Count',
  'if (git status --short) { git reset --hard }',
  'if (git status -s) then git reset --hard; fi',
  'if ((git status)) { git reset --hard }',
  'if ($x) { 1 } elseif (git status) { git reset --hard }',
  'while (git status) { git reset --hard }',
  'while (git status -s) do git reset --hard; done',
  'if (git status) { & { git reset --hard } }',
  'if (git status --short) { . { git reset --hard } }',
  'if (git status) { bash -c "git reset --hard" }',
  'if (git status --short) { Write-Host a } else { git reset --hard }',
  'if (git status --short){git reset --hard}',
  '(bash -c "git reset --hard").Count',
  '((bash -c "git reset --hard")).Count',
  '& { git reset --hard }',
  '. { git reset --hard }',
];
for (const shell of SHELLS) {
  for (const command of BESIDE_STATUS) check(`${shell} refused: ${command}`, hits(command, shell).length > 0);
  for (const command of ['if ($x) { git status }', 'if ($x) { git stash list }', 'if ($x) { git log --oneline }']) {
    check(`${shell} passes: ${command}`, hits(command, shell).length === 0, JSON.stringify(hits(command, shell)));
  }
}
for (const command of BESIDE_STATUS) check(`untrusted quoting: refused: ${command}`, discardsBlind(command));

// The discard walker alone, segment by segment: a line the quoting search also catches must not hide a miss here.
const walked = (command, shell) => {
  const ctx = { hit: (path) => ({ path }), cwd: process.cwd(), shell, vars: new Map(), raw: command, removals: { sweep: (s) => ({ sweep: s.verb }) } };
  return [...segments(command, { shell })].flatMap((seg) => discardHits(seg.text, ctx));
};
// A quote behind the shell's escape opens nothing: the closer and the block after it are still read.
const ESCAPED_QUOTE = [
  ['bash', 'if (test \\") then git reset --hard # "'],
  ['bash', "if (test \\') then git reset --hard # '"],
  ['powershell', 'if (test `") { git reset --hard } # "'],
  ['bash', 'if (git status \\") then git reset --hard; fi'],
  ['powershell', 'if (git status `") { git reset --hard }'],
  ['powershell', 'if (echo "C:\\dir\\") { git reset --hard }'],
];
for (const [shell, command] of ESCAPED_QUOTE) {
  check(`${shell} walker refused: ${command}`, walked(command, shell).length > 0);
  check(`${shell} gate refused: ${command}`, hits(command, shell).length > 0);
  check(`untrusted quoting: refused: ${command}`, discardsBlind(command));
}

const CHILD_LIMIT_MS = 20_000;
for (const shape of Object.keys(HOSTILE)) {
  for (const n of [50, 5000]) {
    const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), TIMED, shape, String(n)], { timeout: CHILD_LIMIT_MS });
    check(`${n} ${shape}, then a hard reset: refused within ${CHILD_LIMIT_MS / 1000} s`, child.status === 0, `status ${child.status} signal ${child.signal}`);
  }
}

// Generated shapes (KIT-T2248): every opener and closer, joined or not to what follows, with quotes and escapes around
// them, and a discard at each position. The whole gate refuses each.
const BLOCKS = [
  (body) => `( ${body} )`, (body) => `(${body})`, (body) => `((${body}))`, (body) => `$(${body})`, (body) => `@(${body})`,
  (body) => `{ ${body}; }`, (body) => `{${body}}`, (body) => `& { ${body} }`, (body) => `if (echo a) { ${body} }`,
  (body) => `if ($x) { echo a } else { ${body} }`, (body) => `while ($x) { ${body} }`, (body) => `x() { ${body}; }`,
  (body) => `if (echo a); then ${body}; fi`, (body) => `foreach ($i in 1) {${body}}`,
];
const NOISE = ['echo b', 'echo "}"', "echo '{'", 'echo \\}', 'echo `}', 'echo "C:\\dir\\"', 'echo \\"', 'echo `"', "echo \\'", 'test ")"', 'echo ${x}', 'echo "$(echo c)"'];
const JOINS = ['', ' ', '; ', ' && ', ' | ', ' & ', '\n'];
const POSITIONS = {
  'after the block': (block, noise, join, call) => `${block(noise)}${join}${call}`,
  'inside the block': (block, noise, join, call) => block(`${noise}; ${call}`),
  'ahead of the block': (block, noise, join, call) => `${call}${join || ' '}${block(noise)}`,
  'between two blocks': (block, noise, join, call) => `${block(noise)}${join}${call}${join || ' '}${block(noise)}`,
  'as the condition': (block, noise, join, call) => `if (${call}) ${block(noise)}`,
};
const shapes = new Set();
for (const block of BLOCKS) {
  for (const noise of NOISE) {
    for (const join of JOINS) {
      for (const [at, place] of Object.entries(POSITIONS)) {
        // A position that takes no join is one shape whatever the join.
        if (join !== ' ' && (at === 'inside the block' || at === 'as the condition')) continue;
        for (const call of ['git reset --hard', 'git restore src/a.rs']) shapes.add(place(block, noise, join, call));
      }
    }
  }
}
// Bash reads `\"` inside double quotes as a quote character, so between two such blocks the call is text in one string.
const textInBash = (command) => (command.split('echo "C:\\dir\\"').length - 1) === 2 && !command.startsWith('git ') && !command.startsWith('if (git ');
// `fi git ...` with nothing between is a syntax error in both shells: neither runs any of that line.
const unrunnable = (command) => /\bfi ?git\b/.test(command);
const passing = [];
for (const command of shapes) {
  for (const shell of SHELLS) {
    if (unrunnable(command) || (shell === 'bash' && textInBash(command))) continue;
    if (hits(command, shell).length === 0) passing.push(`${shell} ${JSON.stringify(command)}`);
  }
}
check(`${shapes.size} generated shapes are refused in both shells`, passing.length === 0, `${passing.length} pass:\n    ${passing.slice(0, 60).join('\n    ')}`);

// A read behind a closer stays a read, and a word glued to a closer is the rest of its word, never a command.
const READS = [
  'echo ${ROOT}/git', 'ls "$(pwd)"/git', 'ls $(pwd)/git', 'ls a{,.bak} ${HOME}/git','echo {a,b} git', 'git log HEAD@{1} --oneline',
  'if ($x) { echo a } git status', '(echo a) | git log --oneline', 'for f in ${DIR}/git/*; do echo $f; done',
];
for (const shell of SHELLS) for (const command of READS) check(`${shell} passes: ${command}`, hits(command, shell).length === 0, JSON.stringify(hits(command, shell)));

// A segment whose groups outrun the reading budget is refused, never judged on the start of each (KIT-T2248).
const OVER_BUDGET = `${'('.repeat(1000)}echo a${')'.repeat(1000)} { git reset ${' '.repeat(5000)} --hard }`;
check('powershell walker refuses a segment with more groups than it can read', walked(OVER_BUDGET, 'powershell').length > 0);
check('powershell gate refuses it', hits(OVER_BUDGET, 'powershell').length > 0);
check('walker refuses the discard behind a closed block', walked('if (echo a) { echo b } git reset --hard', 'powershell').length > 0);
check('untrusted quoting: refuses the discard behind a closed block', discardsBlind('if (echo a) { echo b } git reset --hard'));

console.log(`\nsource-shell-gate-grouped-discard:${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
