#!/usr/bin/env node
// shell-variables-allowlist-chains.test.mjs — whole command shapes through a variable, and what the resolver itself
// reports (KIT-T1080, T1081, T1082, T1882, T2130).
// Run: node hooks/shell-variables-allowlist-chains.test.mjs

import { assignedValues, expandVariables } from './lib/shell-variables.mjs';
import { segments } from './lib/shell-segments.mjs';
import { allowlistHarness } from './shell-variables-allowlist-harness.mjs';
import { tmpDir } from './test-harness.mjs';

const { ok, gate, repo, scratch, BLOCK, PASS, finish } = allowlistHarness('shell-variables-allowlist-chains');

try {
  const pwdCopy = (name, assign, move) => ok(`cp stays blocked: ${name}`, gate(`${assign}; ${move}; cp src/a.cpp "$${name}/b.cpp"`, 'Bash') === BLOCK);
  pwdCopy('PWD', `PWD="${scratch}"`, 'cd src');
  pwdCopy('OLDPWD', `OLDPWD="${scratch}"`, 'cd src');
  pwdCopy('RANDOM', `RANDOM="${scratch}"`, 'true');
  pwdCopy('SECONDS', `SECONDS="${scratch}"`, 'true');
  pwdCopy('LINENO', `LINENO="${scratch}"`, 'true');
  ok('Copy-Item stays blocked: $pwd resolved from an assignment', gate(`$pwd = "${scratch}"; cd src; Copy-Item src/a.cpp "$pwd\\b.cpp"`, 'PowerShell') === BLOCK);

  ok('cp passes: rm, a recursive copy and a subshell child in one chain', gate(`SP="${scratch}"; rm -rf "$SP/after" && cp -r "$SP/base" "$SP/after" && (bash "$SP/run.sh")`, 'Bash') === PASS);
  ok('cp blocks: a subshell child that runs a script the chain just copied into place', gate(`SP="${scratch}"; rm -rf "$SP/after" && cp -r "$SP/base" "$SP/after" && (bash "$SP/after/run.sh")`, 'Bash') === BLOCK);
  ok('cp blocks: an assignment inside a subshell does not reach the parent', gate(`(true; SP="${scratch}"); cp src/a.cpp "$SP/b.cpp"`, 'Bash') === BLOCK);
  ok('cp blocks: a subshell split across segments is not trusted', gate(`SP="${scratch}"; (true; echo hi); cp src/a.cpp "$SP/b.cpp"`, 'Bash') === BLOCK);
  ok('cp blocks: a nested subshell is not trusted', gate(`SP="${scratch}"; ((bash x)); cp src/a.cpp "$SP/b.cpp"`, 'Bash') === BLOCK);
  ok('cp blocks: an assignment alone in a subshell is no command', gate(`SP="${scratch}"; (A=1); cp src/a.cpp "$SP/b.cpp"`, 'Bash') === BLOCK);
  ok('cp blocks: a function named like a safe child', gate(`SP="${scratch}"; bash() { SP=src; }; cp src/a.cpp "$SP/b.cpp"`, 'Bash') === BLOCK);
  ok('rm blocks: an unquoted variable whose value the shell splits (a space) is unresolved, never named through its assignment', gate(`SP="${scratch}"; rm -rf $SP/after.cpp`, 'Bash') === BLOCK);
  const plainScratch = tmpDir('kit-plain-scratch-').replace(/\\/g, '/');
  ok('rm passes: an unquoted variable holding a plain scratch path resolves outside the repo', gate(`SP=${plainScratch}; rm -rf $SP/after.cpp`, 'Bash') === PASS);
  ok('rm blocks: an unquoted variable holding a plain source path resolves to it', gate('SP=src; rm -rf $SP/after.cpp', 'Bash') === BLOCK);
  ok('cp passes: a trailing semicolon after the copy', gate(`SP="${scratch}"; cp src/a.cpp "$SP/b.cpp";`, 'Bash') === PASS);
  ok('cp passes: only the assignment and the copy', gate(`SP="${scratch}"; cp src/a.cpp "$SP/b.cpp"`, 'Bash') === PASS);
  ok('cp blocks: an unresolved destination variable', gate('cp src/a.cpp "$UNKNOWN/b.cpp"', 'Bash') === BLOCK);
  ok('cp blocks: a destination resolved inside the repo', gate(`R=${repo.replace(/\\/g, '/')}; cp src/a.cpp "$R/src/b.cpp"`, 'Bash') === BLOCK);

  const values = (command, shell = 'bash') => {
    const parts = segments(command, { shell });
    return [...assignedValues(parts, shell).get(parts[parts.length - 1])];
  };
  ok('assignedValues: a known-safe command keeps the assignment visible', values('A=x; echo hi; cp a b').join() === 'A,x');
  ok('assignedValues: an unrecognised command leaves nothing visible', values('A=x; frob hi; cp a b').length === 0);
  ok('assignedValues: a command word is judged after quotes are removed', values("A=x; e'c'ho hi; cp a b").join() === 'A,x');
  ok('assignedValues: ambiguous quoting leaves nothing visible', values("A=x; echo $'y'; cp a b").length === 0);
  ok('assignedValues: PWD is never resolved', values('PWD=x; cp a b').length === 0);
  ok('assignedValues: rm keeps the assignment visible', values('A=x; rm -rf a; cp a b').join() === 'A,x');
  ok('assignedValues: a whole-subshell child keeps the assignment visible', values('A=x; (bash run); cp a b').join() === 'A,x');
  ok('assignedValues: a literal bracket test keeps the assignment visible', values('A=x; [ -e y ] && rm y; cp a b').join() === 'A,x');
  ok('assignedValues: a test -v leaves nothing visible', values('A=x; test -v y; cp a b').length === 0);
  ok('assignedValues: a half-open subshell leaves nothing visible', values('A=x; (true; echo hi); cp a b').length === 0);
  ok('assignedValues: an assignment inside a subshell is not visible', values('(true; A=x); cp a b').length === 0);
  ok('assignedValues: PowerShell rm on variable: leaves nothing visible', values('$a = "x"; rm variable:a; cp a b', 'powershell').length === 0);
  const expands = (text, value) => expandVariables(text, new Map([['S', value]]), 'bash');
  ok('expandVariables: an unquoted value with an inner tilde expands', expands('$S/b', '/c/Users/CHRISS~1/t') === '/c/Users/CHRISS~1/t/b');
  ok('expandVariables: an unquoted value that starts with a tilde stays unexpanded', expands('$S/b', '~/t') === '$S/b');
} finally {
  finish();
}
