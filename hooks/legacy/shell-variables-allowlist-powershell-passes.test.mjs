#!/usr/bin/env node
// shell-variables-allowlist-powershell-passes.test.mjs — a PowerShell segment the allowlist knows leaves the variable
// resolved, so the Copy-Item is judged by where it lands (KIT-T1080, T1081, T1082).
// Run: node hooks/shell-variables-allowlist-powershell-passes.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { passes, finish } = allowlistHarness('shell-variables-allowlist-powershell-passes');

try {
  passes('powershell', 'Copy-Item', [
    ['a second copy', 'Copy-Item src/b.cpp "$sp\\c.cpp"'],
    ['-Force', 'Copy-Item src/b.cpp "$sp\\c.cpp" -Force'],
    ['a lower-case cmdlet', 'copy-item src/b.cpp "$sp\\c.cpp"'],
    ['mkdir', 'mkdir x'],
    ['a drive-letter operand', 'Copy-Item "C:\\x\\a.txt" "$sp\\c.cpp"'],
    ['a $env: qualified operand', 'echo "$env:TEMP"'],
    ['a parameter bound with a colon', 'echo hi -Verbose:$true'],
    ['ls', 'ls src'],
    ['cd', 'cd src'],
    ['echo', 'echo hi'],
    ['a preference variable assignment', "$ErrorActionPreference = 'Stop'"],
    ['a file named like a cmdlet', "Copy-Item 'src\\Set-Variable.cpp' \"$sp\\x.bak\""],
    ['a file named source', "Copy-Item 'src\\source.cpp' \"$sp\\x.bak\""],
    ['rm', 'rm "$sp\\c.bak"'],
    ['Remove-Item', 'Remove-Item "$sp\\c.bak" -Force'],
    ['an upper-case RM', 'RM "$sp\\c.bak"'],
    ['a node child', 'node "$sp\\run.mjs"'],
  ]);
} finally {
  finish();
}
