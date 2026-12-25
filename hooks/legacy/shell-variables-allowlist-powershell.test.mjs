#!/usr/bin/env node
// shell-variables-allowlist-powershell.test.mjs — every PowerShell cmdlet, assignment or block that can rebind a
// variable keeps it unresolved, so a Copy-Item through it stays blocked (KIT-T1080, T1081, T1082). The parameter forms
// are in shell-variables-allowlist-powershell-parameters.test.mjs.
// Run: node hooks/shell-variables-allowlist-powershell.test.mjs

import { allowlistHarness } from '../shell-variables-allowlist-harness.mjs';

const { blocked, finish } = allowlistHarness('shell-variables-allowlist-powershell');

try {
  blocked('powershell', 'Copy-Item', [
    ['Set-Variable', 'Set-Variable sp src'],
    ['the sv alias', 'sv sp src'],
    ['the set alias', 'set sp src'],
    ['the nv alias', 'nv sp src -Force'],
    ['the clv alias', 'clv sp'],
    ['the rv alias', 'rv sp'],
    ['a module-qualified cmdlet', 'Microsoft.PowerShell.Utility\\Set-Variable sp src'],
    ['Set-Item on variable:', 'Set-Item variable:sp src'],
    ['New-Item on variable:', 'New-Item variable:sp -Value src -Force'],
    ['Remove-Item on variable:', 'Remove-Item variable:sp'],
    ['Clear-Item on variable:', 'Clear-Item variable:sp'],
    ['Set-Content on a Variable:\\ path', 'Set-Content -Path Variable:\\sp -Value src'],
    ['a provider-qualified Variable:: path', 'Set-Item Microsoft.PowerShell.Core\\Variable::sp src'],
    ['a location moved into variable:', 'cd variable:'],
    ['a copy into variable:', 'Copy-Item src/a.cpp variable:sp'],
    ['a braced assignment', "${sp} = 'src'"],
    ['a scope-qualified assignment', "$script:sp = 'src'"],
    ['a global-qualified assignment', "$global:sp = 'src'"],
    ['a second assignment', "$sp = 'src'"],
    ['a compound assignment', "$sp += 'x'"],
    ['a list assignment', "$sp, $x = 'src', 'y'"],
    ['a [ref] assignment', "([ref]$sp).Value = 'src'"],
    ['an assignment inside parentheses', "echo ($sp = 'src')"],
    ['a cmdlet inside parentheses', 'echo (sv sp src)'],
    ['a cmdlet inside a copy argument', 'Copy-Item a (sv sp src -PassThru)'],
    ['an assignment inside a subexpression', "echo $($sp = 'src')"],
    ['a script block', "& { $sp = 'src' }"],
    ['a dot-sourced script', '. .\\f.ps1'],
    ['Invoke-Expression', 'Invoke-Expression "$sp = 1"'],
    ['the iex alias', "iex '$sp = 1'"],
    ['a foreach loop variable', "foreach ($sp in 'src') { }"],
    ['PSVariable.Set', "$ExecutionContext.SessionState.PSVariable.Set('sp', 'src')"],
  ]);
} finally {
  finish();
}
