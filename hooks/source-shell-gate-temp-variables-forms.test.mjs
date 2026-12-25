#!/usr/bin/env node
// source-shell-gate-temp-variables-forms.test.mjs — KIT-T1906 (review of KIT-T1905): the OS temp variable expands only when
// nothing in the command can have changed it, only in the spelling of the shell that reads it, and only once. Every doubt
// leaves the path as written, which the gate judges as a repo file.
// Run: node hooks/source-shell-gate-temp-variables-forms.test.mjs

import { mkdirSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { hitPathResolver } from './legacy/lib/hit-path-variables.mjs';
import { expandTempVariable } from './lib/temp-variables.mjs';
import { touchHarness } from './source-shell-gate-touch-harness.mjs';

const { repo, run, check, finish } = touchHarness();
const slash = (p) => p.replace(/\\/g, '/');
const environment = { TEMP: 'C:\\Win\\Temp', TMP: 'C:\\Win\\Tmp', TMPDIR: '/var/t/' };
const EXPANDED = 'C:/Win/Temp/a.py';

const expand = (path, command, shell) => expandTempVariable(path, { command, shell, env: environment, tempDir: 'C:/Other' });

// [name, command, shell, path]: the variable is edited, read or bound some other way, so the path stays as written.
const MENTIONS = [
  ['a for loop', 'for TEMP in src; do :; done; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['read', 'read TEMP <<< src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['printf -v', 'printf -v TEMP src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['declare', 'declare TEMP=src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['local', 'f() { local TEMP=src; cat > $TEMP/a.py; }; f', 'bash', '$TEMP/a.py'],
  ['typeset', 'typeset TEMP=src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['export without a value', 'export TEMP; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['unset', 'unset TEMP; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['a default assignment', ': ${TEMP:=src}; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['a name reference', 'declare -n ref=TEMP; ref=src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['a single-quoted path', "cat > '$TEMP/a.py'", 'bash', '$TEMP/a.py'],
  ['an escaped dollar', 'cat > \\$TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['Set-Variable', "Set-Variable TEMP src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['New-Variable', "New-Variable -Name TEMP -Value src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['Set-Item env:', "Set-Item env:TEMP src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['an assignment', "$env:TEMP = 'src'; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['an append', "$env:TEMP += 'x'; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
];
for (const [name, command, shell, path] of MENTIONS) check(`stays as written: ${name}`, expand(path, command, shell) === path);

// [name, command, shell, path]: code that binds the variable at run time without spelling its name.
const DYNAMIC = [
  ['eval', 'eval "$setup"; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['eval after then', 'if true; then eval "$setup"; fi; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['source', 'source env.sh; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['a leading dot-source', '. ./env.sh; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['a dot-source after an operator', 'cd src && . ./env.sh; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['indirect expansion', 'echo ${!n}; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['declare -n', 'declare -n ref=$n; ref=src; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['local -n', 'f() { local -n ref=$n; ref=src; cat > $TEMP/a.py; }; f', 'bash', '$TEMP/a.py'],
  ['a nameref word', 'typeset -n ref=$n; cat > $TEMP/a.py', 'bash', '$TEMP/a.py'],
  ['Invoke-Expression', "Invoke-Expression $s; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['iex', "iex $s; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['Set-Variable by a computed name', "Set-Variable -Name $n -Value src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['New-Variable by a computed name', "New-Variable -Name $n -Value src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['Set-Item with a wildcard', "Set-Item env:T* src; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
  ['a PowerShell dot-source', ". .\\env.ps1; Set-Content $env:TEMP\\a.py -Value 'a'", 'powershell', '$env:TEMP\\a.py'],
];
for (const [name, command, shell, path] of DYNAMIC) check(`stays as written: dynamic ${name}`, expand(path, command, shell) === path);

// [name, shell, path]: the text after the leading reference expands again, so the folder it names is unknown.
const FURTHER_EXPANSION = [
  ['a command substitution', 'bash', '$TEMP/$(cmd)/a.py'],
  ['an arithmetic expansion', 'bash', '$TEMP/$[1+1]/a.py'],
  ['a process substitution in', 'bash', '$TEMP/<(cmd)/a.py'],
  ['a process substitution out', 'bash', '$TEMP/>(cmd)/a.py'],
  ['a backtick substitution', 'bash', '$TEMP/`cmd`/a.py'],
  ['a second variable', 'bash', '$TEMP/$D/a.py'],
  ['a braced second variable', 'bash', '$TEMP/${D}/a.py'],
  ['a PowerShell subexpression', 'powershell', '$env:TEMP\\$(cmd)\\a.py'],
  ['a PowerShell second variable', 'powershell', '$env:TEMP\\$D\\a.py'],
  ['a cmd second variable', 'cmd', '%TEMP%\\%D%\\a.py'],
];
for (const [name, shell, path] of FURTHER_EXPANSION) check(`stays as written: ${name}`, expand(path, path, shell) === path);
check('prose in a script body does not stop the expansion', expand('$TEMP/a.py', 'cat > $TEMP/a.py <<EOF\n# source of truth\nx = foo.eval(1)\nEOF', 'bash') === EXPANDED);

// [name, command, shell, path, expected]: a plain reference, the only mention of the name, expands.
const EXPANDS = [
  ['bash $TEMP', 'cat > $TEMP/a.py', 'bash', '$TEMP/a.py', EXPANDED],
  ['bash ${TEMP}', 'cat > ${TEMP}/a.py', 'bash', '${TEMP}/a.py', EXPANDED],
  ['bash quoted', 'cat > "$TEMP/a.py"', 'bash', '$TEMP/a.py', EXPANDED],
  ['bash two writes below the same variable', 'cat > $TEMP/a.py; cat > $TEMP/b.py', 'bash', '$TEMP/a.py', EXPANDED],
  ['bash a mkdir then a write', 'mkdir -p $TEMP/x && cat > $TEMP/x/a.py', 'bash', '$TEMP/x/a.py', 'C:/Win/Temp/x/a.py'],
  ['PowerShell $env:TEMP', 'Set-Content $env:TEMP\\a.py', 'powershell', '$env:TEMP\\a.py', 'C:/Win/Temp\\a.py'],
  ['PowerShell lower case', 'Set-Content $env:temp\\a.py', 'powershell', '$env:temp\\a.py', 'C:/Win/Temp\\a.py'],
  ['PowerShell ${env:TEMP}', 'Set-Content ${env:TEMP}\\a.py', 'powershell', '${env:TEMP}\\a.py', 'C:/Win/Temp\\a.py'],
  ['cmd %TEMP%', 'echo hi > %TEMP%\\a.py', 'cmd', '%TEMP%\\a.py', 'C:/Win/Temp\\a.py'],
];
for (const [name, command, shell, path, expected] of EXPANDS) check(`expands: ${name}`, expand(path, command, shell) === expected, expand(path, command, shell));

// [name, shell, path]: a spelling another shell reads is no reference in this one.
const SPELLINGS = [
  ['bash reads no %TEMP%', 'bash', '%TEMP%/a.py'],
  ['bash reads no $env:TEMP', 'bash', '$env:TEMP/a.py'],
  ['PowerShell reads no %TEMP%', 'powershell', '%TEMP%\\a.py'],
  ['PowerShell reads no $TEMP', 'powershell', '$TEMP\\a.py'],
  ['PowerShell reads no ${TEMP}', 'powershell', '${TEMP}\\a.py'],
  ['cmd reads no $TEMP', 'cmd', '$TEMP/a.py'],
  ['cmd reads no $env:TEMP', 'cmd', '$env:TEMP/a.py'],
  ['no shell named reads none', '', '$TEMP/a.py'],
  ['bash names are case sensitive', 'bash', '$temp/a.py'],
];
for (const [name, shell, path] of SPELLINGS) check(`stays as written: ${name}`, expand(path, path, shell) === path);

// The resolver expands the path as written once; a value an assignment supplies is never expanded again.
const RESOLVER = [
  ['a variable assigned a temp spelling', "D='%TEMP%/x'\ncat > $D/a.py", 'bash', '$D/a.py', '%TEMP%/x/a.py'],
  ['a variable assigned a $TEMP spelling stays unresolved', "D='$TEMP/x'\ncat > $D/a.py", 'bash', '$D/a.py', '$D/a.py'],
  ['a temp variable then another variable', 'D=..\ncat > $TEMP/$D/a.py', 'bash', '$TEMP/$D/a.py', '$TEMP/../a.py'],
  ['a plain temp reference', 'cat > $TEMP/a.py', 'bash', '$TEMP/a.py', null],
  ['a variable assigned a repo folder', 'D=src\ncat > $D/a.py', 'bash', '$D/a.py', 'src/a.py'],
];
for (const [name, command, shell, path, expected] of RESOLVER) {
  const named = hitPathResolver(command, shell)({ path, segment: command.includes('\n') ? 1 : 0 });
  const ok = expected === null ? slash(named).endsWith('/a.py') && !named.includes('$') : named === expected;
  check(`resolver: ${name}`, ok, named);
}

try {
  mkdirSync(join(repo, '..', 'kit-forms-temp'), { recursive: true });
  const temp = slash(realpathSync.native(join(repo, '..', 'kit-forms-temp')));
  const env = { ...process.env, TEMP: temp, TMP: temp, TMPDIR: temp };
  const heredoc = (target) => `cat > ${target} <<'EOF'\nprint(1)\nEOF`;
  const GATE_TABLE = [
    ['a plain $TEMP write', heredoc('$TEMP/tile.py'), 'Bash', true],
    ['a for loop that binds TEMP', `for TEMP in src; do :; done\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['read that binds TEMP', `read TEMP <<< src\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['a single-quoted $TEMP path is a literal file name', heredoc("'$TEMP/tile.py'"), 'Bash', false],
    ['a variable holding a temp spelling', `D='$TEMP/x'\n${heredoc('$D/tile.py')}`, 'Bash', false],
    ['a variable holding a %TEMP% spelling', `D='%TEMP%/x'\n${heredoc('$D/tile.py')}`, 'Bash', false],
    ['a temp reference then a climbing variable', `D=..\n${heredoc(`$TEMP/$D/${slash(repo).split('/').pop()}/src/tile.py`)}`, 'Bash', false],
    ['$env:TEMP in bash is a literal name', heredoc('$env:TEMP/tile.py'), 'Bash', false],
    ['%TEMP% in PowerShell is a literal name', "Set-Content -Path %TEMP%\\tile.py -Value 'print(1)'", 'PowerShell', false],
    ['$TEMP in PowerShell is no environment variable', "Set-Content -Path $TEMP\\tile.py -Value 'print(1)'", 'PowerShell', false],
    ['$env:TEMP in PowerShell', "Set-Content -Path $env:TEMP\\tile.py -Value 'print(1)'", 'PowerShell', true],
    ['a substitution after the temp reference', heredoc('$TEMP/$(echo ../../x)/src/tile.py'), 'Bash', false],
    ['a quoted temp reference joined to a climbing path', heredoc(`"$TEMP"/../${slash(repo).split('/').pop()}/src/tile.py`), 'Bash', false],
    ['a quoted temp reference joined to a plain name', heredoc('"$TEMP"/tile.py'), 'Bash', true],
    ['eval before the write', `eval "$setup"\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['source before the write', `source env.sh\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['indirect expansion before the write', `echo \${!n}\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['a name reference before the write', `declare -n ref=$n\n${heredoc('$TEMP/tile.py')}`, 'Bash', false],
    ['Invoke-Expression before the write', "Invoke-Expression $s; Set-Content -Path $env:TEMP\\tile.py -Value 'print(1)'", 'PowerShell', false],
    ['Set-Variable binds TEMP',"Set-Variable TEMP src; Set-Content -Path $env:TEMP\\tile.py -Value 'print(1)'", 'PowerShell', false],
  ];
  for (const [name, command, tool, allowed] of GATE_TABLE) {
    const r = run(command, tool, env);
    check(`${allowed ? 'passes' : 'blocks'}: ${name}`, allowed ? r.status === 0 : r.status === 2 && /source-shell-write/.test(r.stderr), r.stderr.slice(0, 160));
  }
} finally {
  finish();
}
