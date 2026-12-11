#!/usr/bin/env node
// source-shell-gate-spaced-path.test.mjs — KIT-T1906: a quoted path holding a space is one path. A PowerShell Set-Content of
// "C:\Users\Chris Sparks\...\x.py" is a write into temp, not a write of a repo file `Sparks\...\x.py`, and a bash redirect or tee to
// a quoted spaced repo path is caught whole. Unquoted forms read as before; a `cd` into the OS temp variable moves the directory
// the later relative write is judged in.
// Run: node hooks/source-shell-gate-spaced-path.test.mjs

import { mkdirSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { redirectTargets } from './lib/redirect-targets.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { touchHarness } from './source-shell-gate-touch-harness.mjs';

const { repo, run, check, finish } = touchHarness();
const slash = (p) => p.replace(/\\/g, '/');

const WIN_TEMP = 'C:/Users/Chris Sparks/AppData/Local/Temp';
const POSIX_TEMP = '/tmp dir';
const paths = (command, shell, tempDir) => shellSourceWrites(command, { shell, tempDir }).map((h) => h.path);

// [name, command, shell, tempDir, expected hit paths]
const SCAN_TABLE = [
  ['PowerShell Set-Content into a spaced temp path', 'Set-Content "C:\\Users\\Chris Sparks\\AppData\\Local\\Temp\\x.py" -Value \'a\'', 'powershell', WIN_TEMP, []],
  ['PowerShell Set-Content -Path into a spaced temp path', 'Set-Content -Path "C:\\Users\\Chris Sparks\\AppData\\Local\\Temp\\x.py" -Value \'a\'', 'powershell', WIN_TEMP, []],
  ['PowerShell Out-File into a spaced temp path', 'Out-File -FilePath "C:\\Users\\Chris Sparks\\AppData\\Local\\Temp\\x.py"', 'powershell', WIN_TEMP, []],
  ['PowerShell >> into a spaced temp path', 'Write-Output hi >> "C:\\Users\\Chris Sparks\\AppData\\Local\\Temp\\x.py"', 'powershell', WIN_TEMP, []],
  ['PowerShell single-quoted spaced temp path', "Set-Content 'C:\\Users\\Chris Sparks\\AppData\\Local\\Temp\\x.py' -Value 'a'", 'powershell', WIN_TEMP, []],
  ['PowerShell Set-Content into a spaced repo path', 'Set-Content "C:\\my repo\\src\\x.py" -Value \'a\'', 'powershell', WIN_TEMP, ['C:/my repo/src/x.py']],
  ['PowerShell Out-File into a spaced repo path', 'Out-File -FilePath "C:\\my repo\\src\\x.py"', 'powershell', WIN_TEMP, ['C:/my repo/src/x.py']],
  ['PowerShell >> into a spaced repo path', 'Write-Output hi >> "C:\\my repo\\src\\x.py"', 'powershell', WIN_TEMP, ['C:/my repo/src/x.py']],
  ['bash > into a quoted spaced temp path', 'echo hi > "/tmp dir/x.py"', 'bash', POSIX_TEMP, []],
  ['bash >> into a single-quoted spaced temp path', "echo hi >> '/tmp dir/x.py'", 'bash', POSIX_TEMP, []],
  ['bash tee into a quoted spaced temp path', 'echo hi | tee "/tmp dir/x.py"', 'bash', POSIX_TEMP, []],
  ['bash > with an escaped space into temp', 'echo hi > /tmp\\ dir/x.py', 'bash', POSIX_TEMP, []],
  ['bash > into a quoted spaced repo path', 'echo hi > "/my repo/src/x.py"', 'bash', POSIX_TEMP, ['/my repo/src/x.py']],
  ['bash >> into a single-quoted spaced repo path', "echo hi >> '/my repo/src/x.py'", 'bash', POSIX_TEMP, ['/my repo/src/x.py']],
  ['bash tee into a quoted spaced repo path', 'echo hi | tee "/my repo/src/x.py"', 'bash', POSIX_TEMP, ['/my repo/src/x.py']],
  ['bash tee -a into a quoted spaced repo path', 'echo hi | tee -a "/my repo/src/x.py"', 'bash', POSIX_TEMP, ['/my repo/src/x.py']],
  ['bash > with an escaped space into the repo', 'echo hi > /my\\ repo/src/x.py', 'bash', POSIX_TEMP, ['/my repo/src/x.py']],
  ['unquoted > into the repo', 'echo hi > src/x.py', 'bash', POSIX_TEMP, ['src/x.py']],
  ['unquoted > into temp', `echo hi > ${slash(tmpdir())}/x.py`, 'bash', slash(tmpdir()), []],
  ['unquoted tee into the repo', 'echo hi | tee src/x.py', 'bash', POSIX_TEMP, ['src/x.py']],
  ['unquoted PowerShell Set-Content into the repo', "Set-Content src\\x.py -Value 'a'", 'powershell', WIN_TEMP, ['src/x.py']],
  ['a quoted path without a space still reads', 'echo hi > "src/x.py"', 'bash', POSIX_TEMP, ['src/x.py']],
  ['> target of adjacent quoted and bare pieces', 'echo hi > "src/"x.py', 'bash', POSIX_TEMP, ['src/x.py']],
  ['> target of single then double quoted pieces', 'echo hi > \'src/\'"x.py"', 'bash', POSIX_TEMP, ['src/x.py']],
  ['> target of a quoted spaced folder then a bare name', 'echo hi > "src/my dir"/x.py', 'bash', POSIX_TEMP, ['src/my dir/x.py']],
  ['> target of a quoted spaced temp folder then a bare name', 'echo hi > "/tmp dir/"x.py', 'bash', POSIX_TEMP, []],
  ['PowerShell > target of adjacent quoted pieces', 'Write-Output hi > \'src/\'"x.py"', 'powershell', WIN_TEMP, ['src/x.py']],
  ['a substitution in a quoted operand stays judged','tee "$(echo src/x.py)"', 'bash', POSIX_TEMP, ['src/x.py']],
  ['a quoted command that holds the tool judges its words', 'sh -c "tee src/x.py && echo ok"', 'bash', POSIX_TEMP, ['src/x.py']],
];
for (const [name, command, shell, tempDir, expected] of SCAN_TABLE) {
  const got = paths(command, shell, tempDir);
  check(`scan: ${name}`, JSON.stringify(got) === JSON.stringify(expected), `got ${JSON.stringify(got)}`);
}

const UNREADABLE = redirectTargets('echo hi > "src/a"x.py"', false, 'bash');
check('a target the lexer cannot read as one word is judged raw too', UNREADABLE.includes('src/ax.py') && UNREADABLE.includes('src/a'), JSON.stringify(UNREADABLE));
const ESCAPED = redirectTargets('echo hi > src/\\x.py', false, 'bash');
check('under bash an escaped target is judged as written and with its escapes resolved', ESCAPED.includes('src/\\x.py') && ESCAPED.includes('src/x.py'), JSON.stringify(ESCAPED));
check('an escaped repo path under bash is refused with its resolved path', paths('echo hi > src/\\x.py', 'bash', POSIX_TEMP).includes('src/x.py'));
check('an escaped temp path under bash is allowed', paths('echo hi > /tmp\\ dir/x\\.py', 'bash', POSIX_TEMP).length === 0, JSON.stringify(paths('echo hi > /tmp\\ dir/x\\.py', 'bash', POSIX_TEMP)));
check('a plain target under bash is the same path both ways', redirectTargets('echo hi > src/x.py', false, 'bash').every((target) => target === 'src/x.py'));
check('a plain target is one hit', paths('echo hi > src/x.py', 'bash', POSIX_TEMP).length === 1);
check('PowerShell keeps its single reading', JSON.stringify(redirectTargets('echo hi > src\\x.py', false, 'powershell')) === '["src\\\\x.py"]', JSON.stringify(redirectTargets('echo hi > src\\x.py', false, 'powershell')));
check('a redirect to a descriptor names no file', redirectTargets('cmd 2>&1 >&2', false, 'bash').length === 0);
check('a redirect inside quotes is skipped when quotes are outside', redirectTargets('echo "a > b.py"', true, 'bash').length === 0);

try {
  mkdirSync(join(repo, 'src', 'my dir'), { recursive: true });
  const spacedTemp = join(repo, '..', 'kit spaced temp');
  mkdirSync(join(spacedTemp, 'claude'), { recursive: true });
  const temp = slash(realpathSync.native(spacedTemp));
  const env = { ...process.env, TEMP: temp, TMP: temp, TMPDIR: temp };
  const root = slash(repo);
  const heredoc = (target) => `cat > ${target} <<'EOF'\nprint(1)\nEOF`;

  const GATE_TABLE = [
    ['bash heredoc into a quoted spaced temp path', heredoc(`"${temp}/x.py"`), 'Bash', true],
    ['bash tee into a quoted spaced temp path', `echo hi | tee "${temp}/x.py"`, 'Bash', true],
    ['bash cd into a quoted spaced temp folder then a relative write', `cd "${temp}/claude" && ${heredoc('x.py')}`, 'Bash', true],
    ['bash cd $TEMP/claude then a relative write', `cd $TEMP/claude && ${heredoc('x.py')}`, 'Bash', true],
    ['bash cd "$TEMP/claude" then a relative write', `cd "$TEMP/claude" && ${heredoc('x.py')}`, 'Bash', true],
    ['bash cd ${TEMP} then a relative write', `cd \${TEMP}/claude && ${heredoc('x.py')}`, 'Bash', true],
    ['PowerShell Set-Content into a quoted spaced temp path', `Set-Content "${temp}/x.py" -Value 'print(1)'`, 'PowerShell', true],
    ['PowerShell Out-File into a quoted spaced temp path', `Out-File -FilePath "${temp}/x.py"`, 'PowerShell', true],
    ['PowerShell >> into a quoted spaced temp path', `Write-Output hi >> "${temp}/x.py"`, 'PowerShell', true],
    ['PowerShell cd $env:TEMP\\claude then a relative write', "cd $env:TEMP\\claude; Set-Content x.py -Value 'print(1)'", 'PowerShell', true],
    ['bash heredoc into a quoted spaced repo path', heredoc('"src/my dir/tile.py"'), 'Bash', false],
    ['bash heredoc into an absolute quoted spaced repo path', heredoc(`"${root}/src/my dir/tile.py"`), 'Bash', false],
    ['bash tee into a quoted spaced repo path', 'echo hi | tee "src/my dir/tile.py"', 'Bash', false],
    ['bash >> into a quoted spaced repo path', 'echo hi >> "src/my dir/tile.py"', 'Bash', false],
    ['bash cd into the repo then a relative write', `cd src && ${heredoc('x.py')}`, 'Bash', false],
    ['bash cd into a spaced repo folder then a relative write', `cd "src/my dir" && ${heredoc('x.py')}`, 'Bash', false],
    ['PowerShell Set-Content into a quoted spaced repo path', "Set-Content \"src\\my dir\\tile.py\" -Value 'print(1)'", 'PowerShell', false],
    ['PowerShell Out-File into a quoted spaced repo path', 'Out-File -FilePath "src\\my dir\\tile.py"', 'PowerShell', false],
    ['PowerShell >> into a quoted spaced repo path', 'Write-Output hi >> "src\\my dir\\tile.py"', 'PowerShell', false],
    ['PowerShell cd into the repo then a relative write', "cd src; Set-Content x.py -Value 'print(1)'", 'PowerShell', false],
  ];
  for (const [name, command, tool, allowed] of GATE_TABLE) {
    const r = run(command, tool, env);
    const blocked = r.status === 2 && /source-shell-write/.test(r.stderr);
    check(`${allowed ? 'passes' : 'blocks'}: ${name}`, allowed ? r.status === 0 : blocked && /my dir|x\.py/.test(r.stderr), r.stderr.slice(0, 200));
  }
  const named = run('echo hi | tee "src/my dir/tile.py"', 'Bash', env);
  check('the block names the whole spaced path', named.stderr.includes('src/my dir/tile.py'), named.stderr.slice(0, 200));
} finally {
  finish();
}
