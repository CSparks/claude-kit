// source-shell-gate-grouped-discard (KIT-T2233): a git call inside a group, a subexpression or a nested group is judged as the
// same call without it, in both shells, with plain and with untrusted quoting. `(git status).Count` reads as `git status`.
// A group changes nothing for `git stash pop`, `apply`, `drop` and `clear`.
// Run: node hooks/source-shell-gate-grouped-discard.test.mjs

import { discardsBlind } from './lib/git-discards.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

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

console.log(`\nsource-shell-gate-grouped-discard: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
