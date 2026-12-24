// source-shell-gate-status-label (KIT-T2221): a status line that prints "git status: <count>" and counts stashes reads only, and
// passes in both shells. `(git stash list).Count` and `(git stash show).Count` read too. Every git call that moves or overwrites
// files stays refused in the same position, and a call that only restores a stash entry is judged as before.
// Run: node hooks/source-shell-gate-status-label.test.mjs

import { discardsBlind } from './lib/git-discards.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const SHELLS = ['powershell', 'bash'];
const each = (verdict, name, command, expected) => {
  for (const shell of SHELLS) {
    const hits = shellSourceWrites(command, { shell });
    check(`${shell} ${verdict}: ${name}`, (hits.length > 0) === expected, expected ? command : JSON.stringify(hits));
  }
};
const passed = (name, command) => each('passes', name, command, false);
const refused = (name, command) => each('refused', name, command, true);

const CD = String.raw`Set-Location D:\dev\marblequest`;
const count = (label, call) => `${CD}; "${label}: $((${call} | Measure-Object).Count)"`;
const REPORTED = [
  String.raw`$b=Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(cargo|rustc)\.exe$' }`,
  String.raw`"marblequest.exe present: $(Test-Path D:\dev\marblequest\target\debug\marblequest.exe)"`,
  CD,
  '"changed files in git status: $((git status --short | Measure-Object).Count); stashes: $((git stash list | Measure-Object).Count)"',
].join('; ');

passed('the reported status line', REPORTED);
passed('the smallest refused form, a label reading git status:', count('in git status', 'ls'));
passed('a stash list count', count('stashes', 'git stash list'));
passed('a stash show count', count('stashed', 'git stash show'));
passed('a grouped stash list', `${CD}; (git stash list).Count`);
passed('a grouped stash show', `${CD}; "s: $((git stash show).Count)"`);

for (const call of ['git stash', 'git stash push', 'git stash -u']) refused(`${call} in a group`, `${CD}; (${call}).Count`);
for (const call of ['git stash', 'git stash push', 'git stash -u', 'git checkout -- src/a.rs', 'git restore src/a.rs', 'git reset --hard']) {
  refused(`${call} counted beside the label`, count('in git status', call));
}
for (const action of ['pop', 'apply', 'drop', 'clear']) {
  refused(`git stash ${action} in a group`, `${CD}; (git stash ${action}).Count`);
  refused(`git stash ${action} counted beside the label`, count('in git status', `git stash ${action}`));
}
check('the label stays a call outside the allow-list when a discard shares its piece', discardsBlind('"in git status: " git stash drop'));
check('the label alone is read as a status call', !discardsBlind('"in git status: 1"'));
refused('another word with a colon after git', count('in git stash', 'ls'));
refused('a discard after the label', `${count('in git status', 'ls')}; git restore src/a.rs`);

console.log(`\nsource-shell-gate-status-label: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
