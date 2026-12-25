#!/usr/bin/env node
// shell-variables-allowlist-powershell-parameters.test.mjs — a PowerShell parameter, drive or call that can bind a
// variable keeps it unresolved, so a Copy-Item through it stays blocked (KIT-T1080, T1081, T1082).
// Run: node hooks/shell-variables-allowlist-powershell-parameters.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { ok, gate, blocked, BLOCK, finish } = allowlistHarness('shell-variables-allowlist-powershell-parameters');

try {
  blocked('powershell', 'Copy-Item', [
    ['-OutVariable', 'Copy-Item a b -OutVariable sp'],
    ['-ErrorVariable', 'Copy-Item a b -ErrorVariable sp'],
    ['-WarningVariable', 'Copy-Item a b -WarningVariable sp'],
    ['-InformationVariable', 'Copy-Item a b -InformationVariable sp'],
    ['-PipelineVariable', 'Copy-Item a b -PipelineVariable sp'],
    ['the -ov alias', 'echo hi -ov sp'],
    ['the -ev alias', 'echo hi -ev sp'],
    ['the -wv alias', 'echo hi -wv sp'],
    ['the -iv alias', 'echo hi -iv sp'],
    ['the -pv alias', 'echo hi -pv sp'],
    ['an abbreviated -OutV', 'Copy-Item a b -OutV sp'],
    ['the colon form -ErrorVariable:sp', 'Copy-Item a b -ErrorVariable:sp'],
    ['an en-dash parameter prefix', 'echo hi \u2013ov sp'],
    ['-OutVariable on echo', 'echo hi -OutVariable sp'],
    ['-ErrorVariable on ls', 'ls -ErrorVariable sp'],
    ['a splatted parameter table', 'echo @opts'],
    ['a backtick-split variable: drive', 'cd Var`iable:'],
    ['backtick-split variable: operands', 'Copy-Item Var`iable:PWD Var`iable:sp'],
    ['a backtick-split -OutVariable', 'echo hi -O`utVariable sp'],
    ['a wildcard drive', 'cd Var*:'],
    ['the function: drive', 'cd function:'],
    ['the env: drive', 'cd env:'],
    ['a drive bound to a parameter', 'echo hi -Path:variable:sp'],
    ['a command named by a variable', '& $cmd sp'],
    ['an unlisted cmdlet', 'Get-Variable sp'],
    ['the rm alias on variable:', 'rm variable:sp'],
    ['Remove-Item on a Variable:: path', 'Remove-Item Microsoft.PowerShell.Core\\Variable::sp'],
    ['rm -OutVariable', 'rm x -OutVariable sp'],
    ['rm of an alias drive', 'rm Alias:cp'],
    ['rm of a function drive', 'rm function:cp'],
    ['rm inside parentheses', 'echo (rm x)'],
  ]);
  ok('Copy-Item blocks: an unresolved variable', gate('Copy-Item src/a.cpp "$sp\\b.cpp"', 'PowerShell') === BLOCK);
} finally {
  finish();
}
