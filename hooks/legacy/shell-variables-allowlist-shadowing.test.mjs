#!/usr/bin/env node
// shell-variables-allowlist-shadowing.test.mjs — a bash segment that changes which program a word runs, expands a
// default, reads into a name, substitutes or groups keeps the variable unresolved (KIT-T1080, T1081, T1082).
// Run: node hooks/shell-variables-allowlist-shadowing.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { blocked, finish } = allowlistHarness('shell-variables-allowlist-shadowing');

try {
  blocked('bash', 'cp', [
    ['a PATH assignment', 'export PATH=/x:src'],
    ['a PATH prefix on a listed command', 'PATH=/x echo hi'],
    ['an IFS prefix on a listed command', 'IFS=/ echo hi'],
    ['an arithmetic command', 'N=SP; (( $N=1 ))'],
    ['let', 'N=SP; let "$N=1"'],
    ['an old arithmetic expansion', 'N=SP; echo $[$N=1]'],
    ['a := default expansion', 'echo ${SP:=src}'],
    ['a = default expansion', 'echo ${SP=src}'],
    ['a colon command with :=', ': ${SP:=src}'],
    ['an array subscript assignment', 'N=SP; a[$N=1]=x'],
    ['read', 'read SP <<< src'],
    ['printf -v', 'printf -v SP %s src'],
    ['mapfile', 'mapfile SP < f'],
    ['getopts', 'getopts a SP'],
    ['a for loop', 'for SP in src; do true; done'],
    ['a while read loop', 'while read SP; do true; done'],
    ['unset', 'unset SP'],
    ['a command substitution', 'echo $(true)'],
    ['a backtick substitution', 'echo `true`'],
    ['a process substitution', 'echo <(true)'],
    ['a funsub', 'echo ${ SP=src; }'],
    ['a pipe funsub', 'echo ${|true}'],
    ['a command named by a variable', '$CMD f'],
    ['a braced command name', '${CMD} f'],
    ['a function shadowing cp', 'cp() { SP=src; }'],
    ['an alias shadowing cp', "alias cp='SP=src; cp'"],
    ['a subshell command word', 'bash -c "SP=src"'],
    ['a brace group', '{ SP=src; }'],
    ['a path-qualified command', '/bin/echo hi'],
    ['a command prefixed by an assignment and eval', 'N=S; X=1 eval "$N"P=src'],
    ['a plain eval', 'N=S; eval "$N"P=src'],
    ['an upper-case command word', 'Echo hi'],
    ['a conditional second assignment', 'true && SP=src'],
    ['IFS assignment', 'IFS=/'],
    ['an IFS declaration', 'export IFS=/'],
  ]);
} finally {
  finish();
}
