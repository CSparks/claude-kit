#!/usr/bin/env node
// shell-variables-allowlist.test.mjs — a variable resolves only when every segment of the command is a known-safe
// command (KIT-T1080, T1081, T1082). A cp whose destination variable the command assigns once is judged by where it
// lands; any segment the allowlist does not recognise keeps the variable unresolved, so the copy stays blocked. This file
// holds the bash evaluating, declaring and test segments; shell-variables-allowlist-*.test.mjs hold the rest.
// Run: node hooks/shell-variables-allowlist.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { blocked, finish } = allowlistHarness('shell-variables-allowlist');

try {
  blocked('bash', 'cp', [
    ['a quote-split eval', "N=S; e'v'al \"$N\"P=src"],
    ['a double-quote-split eval', 'N=S; ev"al" "$N"P=src'],
    ['a backslash eval', 'N=S; \\eval "$N"P=src'],
    ['a quoted source', '"source" f'],
    ['a half-quoted source', "s'ource' f"],
    ['a quoted dot', "'.' f"],
    ['a quote-split unset', "un'set' SP"],
    ['declare -n', 'declare -n R=SP; R=src'],
    ['typeset -n', 'typeset -n R=SP; R=src'],
    ['local -n', 'local -n R=SP; R=src'],
    ['export -n', 'export -n SP'],
    ['a second declare', 'declare SP=src'],
    ['arithmetic expansion', 'N=SP; echo $(($N=1))'],
    ['a test -v of a plain name', 'test -v src'],
    ['a quoted test -v', 'test "-v" src'],
    ['a test operator a variable supplies', 'O=-v; test $O src'],
    ['a test operand a variable supplies', 'test -e "$F"'],
    ['a brace-expanded test operand', 'test {-v,src}'],
    ['a backslash-hidden test -v subscript', 'N=SP; test -v a\\[$N=1]'],
    ['an empty-quote-hidden test -v subscript', 'N=SP; test -v a""[$N=1]'],
    ['a bracket test -v subscript', 'N=SP; [ -v "a[$N=1]" ]'],
    ['a test -v subscript', 'N=SP; test -v "a[$N=1]"'],
  ]);
} finally {
  finish();
}
