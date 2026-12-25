#!/usr/bin/env node
// shell-variables-allowlist-passes.test.mjs — a bash segment the allowlist knows leaves the variable resolved, so the
// copy is judged by where it lands (KIT-T1080, T1081, T1082, T1562).
// Run: node hooks/shell-variables-allowlist-passes.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { passes, finish } = allowlistHarness('shell-variables-allowlist-passes');

try {
  passes('bash', 'cp', [
    ['mkdir', 'mkdir -p "$SP/d"'],
    ['cd', 'cd src'],
    ['echo', 'echo hi'],
    ['true', 'true'],
    ['a test of literal operands', 'test -d src'],
    ['a bracket test of literal operands', '[ ! -e "x y" ]'],
    ['ls', 'ls src'],
    ['pwd', 'pwd'],
    ['an unrelated assignment', 'A=1'],
    ['an unrelated export', 'export A=1'],
    ['an unrelated declare', 'declare A=1'],
    ['a second copy', 'cp src/b.cpp "$SP/c.cpp"'],
    ['a move', 'mv "$SP/c.cpp" "$SP/d.cpp"'],
    ['a prefix assignment on a listed command', 'A=1 echo hi'],
    ['a quoted listed command', '"echo" hi'],
    ['an empty segment', ''],
    ['hooks/source-x.mjs as an operand', 'cp hooks/source-x.mjs "$SP/x.bak"'],
    ['src\\source.cpp as an operand', "cp 'src\\source.cpp' \"$SP/x.bak\""],
    ['C:\\source as an operand', "cp 'C:\\source' \"$SP/x.bak\""],
    ['a file named eval-utils.cpp', 'cp src/eval-utils.cpp "$SP/x.bak"'],
    ['a file named unset-x.cpp', 'cp src/unset-x.cpp "$SP/x.bak"'],
    ['rm', 'rm "$SP/c.bak"'],
    ['rm -rf', 'rm -rf "$SP/d"'],
    ['rmdir', 'rmdir "$SP/d"'],
    ['a bash child', 'bash "$SP/run.sh"'],
    ['an sh child', 'sh "$SP/run.sh"'],
    ['a node child', 'node "$SP/run.mjs"'],
    ['a whole subshell around a child', '(bash "$SP/run.sh")'],
    ['a whole subshell around cd', '(cd src)'],
    ['a child whose own script text names no variable', 'bash -c "echo hi"'],
  ]);
} finally {
  finish();
}
