#!/usr/bin/env node
// source-shell-gate-temp-variables.test.mjs — KIT-T1905: a shell write of a source-extension file that lands under the OS temp
// folder (the session scratchpad and the Claude temp folder live there) is no hand write, however the command names the folder:
// an environment variable ($TEMP, ${TMPDIR}, $env:TEMP, %TEMP%), the 8.3 short name, the long form, or /tmp. A write into the repo
// stays blocked, including a path that merely holds the word temp, a variable the command reassigns, and a `..` climb out of temp.
// Run: node hooks/source-shell-gate-temp-variables.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { isSourcePath, isTempPath } from './lib/source-path.mjs';
import { expandTempVariable } from './lib/temp-variables.mjs';
import { touchHarness } from './source-shell-gate-touch-harness.mjs';

const { repo, run, check, expectPass, expectBlock, finish } = touchHarness();

const slash = (p) => p.replace(/\\/g, '/');
const shortForm = (dir) => {
  try {
    const out = execFileSync('cmd', ['/c', `for %I in ("${dir}") do @echo %~sI`], { encoding: 'utf8', windowsVerbatimArguments: true }).trim();
    return /~\d/.test(out) ? slash(out) : '';
  } catch { return ''; }
};

try {
  const tempDir = join(repo, '..', 'kit-temp-variables-folder');
  mkdirSync(join(tempDir, 'claude', 'scratchpad'), { recursive: true });
  const longTemp = slash(realpathSync.native(tempDir));
  const shortTemp = process.platform === 'win32' ? shortForm(longTemp) : '';
  const env = { ...process.env, TEMP: longTemp, TMP: longTemp, TMPDIR: longTemp };
  const gate = (command, tool) => run(command, tool, env);
  const pass = (name, command, tool) => check(`passes: ${name}`, gate(command, tool).status === 0, gate(command, tool).stderr.slice(0, 160));
  const block = (name, command, tool) => { const r = gate(command, tool); check(`blocks: ${name}`, r.status === 2 && /source-shell-write/.test(r.stderr), r.stderr.slice(0, 160)); };
  const heredoc = (path) => `cat > ${path} <<'EOF'\nprint(1)\nEOF`;
  const root = slash(repo);

  const BASH_PASS = [
    ['$TEMP', heredoc('$TEMP/tile.py')],
    ['a quoted $TEMP', heredoc('"$TEMP/tile.py"')],
    ['${TEMP}', heredoc('${TEMP}/tile.py')],
    ['$TMP', heredoc('$TMP/tile.py')],
    ['$TMPDIR', heredoc('$TMPDIR/tile.py')],
    ['$TEMP and a subfolder', heredoc('$TEMP/claude/scratchpad/tile.py')],
    ['the long form', heredoc(`"${longTemp}/tile.py"`)],
    ['the scratchpad path under temp, folder not made yet', heredoc(`"${longTemp}/claude/never-made/scratchpad/tile.py"`)],
    ['a cd into the scratchpad then a bare name', `cd "${longTemp}/claude/scratchpad" && ${heredoc('tile.py')}`],
    ['a POSIX /tmp path', heredoc('/tmp/tile.py')],
    ['a variable the command sets to a literal temp path', `D="${longTemp}/claude"\n${heredoc('"$D/tile.py"')}`],
  ];
  for (const [name, command] of BASH_PASS) pass(name, command);
  if (shortTemp) {
    pass('the 8.3 short form', heredoc(`"${shortTemp}/tile.py"`));
    pass('the short form of the scratchpad folder', heredoc(`"${shortTemp}/claude/scratchpad/tile.py"`));
    check('the short form differs from the long form (the case is real)', shortTemp.toLowerCase() !== longTemp.toLowerCase(), shortTemp);
  }

  const POWERSHELL_PASS = [
    ['$env:TEMP', "Set-Content -Path $env:TEMP\\tile.py -Value 'print(1)'"],
    ['$env:TMP', "Set-Content -Path $env:TMP\\tile.py -Value 'print(1)'"],
    ['a quoted $env:TEMP', "Set-Content -Path \"$env:TEMP\\tile.py\" -Value 'print(1)'"],
  ];
  if (shortTemp) POWERSHELL_PASS.push(['a short-form Windows path', `Set-Content -Path "${shortTemp.replace(/\//g, '\\')}\\tile.py" -Value 'print(1)'`]);
  for (const [name, command] of POWERSHELL_PASS) pass(`PowerShell ${name}`, command, 'PowerShell');

  const BASH_BLOCK = [
    ['a repo path holding the word temp', heredoc('temp/tile.py')],
    ['a repo path under a tmp folder', heredoc('src/tmp/tile.py')],
    ['a repo file named for temp', heredoc('src/temp_tile.py')],
    ['an absolute repo path (the repo is not the temp folder)', heredoc(`${root}/src/tile.py`)],
    ['a different variable that starts with TEMP', heredoc('$TEMPLATES/tile.py')],
    ['a variable the command points at the repo', `TEMP=src\n${heredoc('$TEMP/tile.py')}`],
    ['a variable assigned from the repo after use', `${heredoc('$TEMP/tile.py').replace('$TEMP', '$OTHER')}`],
    ['a climb out of temp into the repo', heredoc(`$TEMP/../${root.split('/').pop()}/src/tile.py`)],
    ['a short-form climb out of temp into the repo', heredoc(`"${shortTemp || longTemp}/../${root.split('/').pop()}/src/tile.py"`)],
    ['a temp name in the middle of a repo path', heredoc('src/$TEMP/tile.py')],
    ['a variable built from another variable stays unresolved', `D=$TEMP/claude\n${heredoc('$D/tile.py')}`],
    ['the command reassigns TEMP behind ||', `true || TEMP=src; ${heredoc('$TEMP/tile.py')}`],
    ['the command exports TEMP', `export TEMP=src; ${heredoc('$TEMP/tile.py')}`],
    ['the command edits TEMP through the environment', `node -e "process.env.TEMP='src'"; export TEMP=src; ${heredoc('${TEMP}/tile.py')}`],
  ];
  for (const [name, command] of BASH_BLOCK) block(name, command);

  const POWERSHELL_BLOCK = [
    ['a repo path holding the word temp', "Set-Content -Path temp\\tile.py -Value 'print(1)'"],
    ['a repo path through $env:TEMP\\..', `Set-Content -Path $env:TEMP\\..\\${root.split('/').pop()}\\src\\tile.py -Value 'print(1)'`],
    ['a repo file by a plain relative path', "Set-Content -Path src\\tile.py -Value 'print(1)'"],
    ['a TEMP set to the repo first', "$env:TEMP = 'src'; Set-Content -Path $env:TEMP\\tile.py -Value 'print(1)'"],
    ['%TEMP% is cmd spelling, a literal name here', "Set-Content -Path %TEMP%\\tile.py -Value 'print(1)'"],
  ];
  for (const [name, command] of POWERSHELL_BLOCK) block(`PowerShell ${name}`, command, 'PowerShell');

  // Path table: which paths count as temp, independent of the spelling of the folder (Windows and POSIX styles).
  const WIN_TEMP = 'C:/Users/Someone/AppData/Local/Temp';
  const TEMP_TABLE = [
    [`${WIN_TEMP}/claude/scratchpad/tile.py`, WIN_TEMP, true],
    [`${WIN_TEMP.replace(/\//g, '\\')}\\claude\\tile.py`, WIN_TEMP, true],
    [`${WIN_TEMP.toLowerCase()}/tile.py`, WIN_TEMP, true],
    ['/var/folders/ab/T/claude/tile.py', '/var/folders/ab/T', true],
    ['/tmp/tile.py', slash(tmpdir()), true],
    ['/private/tmp/claude-501/scratchpad/tile.py', '/var/folders/ab/T', true],
    [`${WIN_TEMP}/../tile.py`, WIN_TEMP, false],
    [`${WIN_TEMP}/a/../../Documents/tile.py`, WIN_TEMP, false],
    ['/tmp/../home/me/repo/tile.py', '/var/folders/ab/T', false],
    ['/private/tmp/../home/me/tile.py', '/var/folders/ab/T', false],
    ['C:/repo/temp/tile.py', WIN_TEMP, false],
    ['C:/repo/src/Temp/tile.py', WIN_TEMP, false],
    ['temp/tile.py', WIN_TEMP, false],
    ['/home/me/repo/tmp/tile.py', '/var/folders/ab/T', false],
    [`${WIN_TEMP}-old/tile.py`, WIN_TEMP, false],
  ];
  for (const [path, dir, expected] of TEMP_TABLE) check(`isTempPath(${path}) is ${expected}`, isTempPath(path, dir) === expected);
  check('a source path in temp is not a hand-authored source path', !isSourcePath(`${WIN_TEMP}/tile.py`, WIN_TEMP));
  check('a source path in the repo is one', isSourcePath('C:/repo/src/tile.py', WIN_TEMP));

  // Variable table: the leading temp variable becomes the folder; any other shape is left as written.
  const environment = { TEMP: 'C:\\Win\\Temp', TMP: 'C:\\Win\\Tmp', TMPDIR: '/var/t/' };
  const EXPAND_TABLE = [
    ['$TEMP/a.py', '', 'bash', 'C:/Win/Temp/a.py'],
    ['${TEMP}/a.py', '', 'bash', 'C:/Win/Temp/a.py'],
    ['$TMP\\a.py', '', 'bash', 'C:/Win/Tmp\\a.py'],
    ['$TMPDIR/a.py', '', 'bash', '/var/t/a.py'],
    ['$env:TEMP/a.py', '', 'powershell', 'C:/Win/Temp/a.py'],
    ['$env:tmp/a.py', '', 'powershell', 'C:/Win/Tmp/a.py'],
    ['%TEMP%/a.py', '', 'cmd', 'C:/Win/Temp/a.py'],
    ['$TEMP', '', 'bash', 'C:/Win/Temp'],
    ['$TEMPLATES/a.py', '', 'bash', '$TEMPLATES/a.py'],
    ['src/$TEMP/a.py', '', 'bash', 'src/$TEMP/a.py'],
    ['$HOME/a.py', '', 'bash', '$HOME/a.py'],
    ['$TEMP/a.py', 'TEMP=src', 'bash', '$TEMP/a.py'],
    ['$env:TEMP/a.py', "$env:TEMP = 'src'", 'powershell', '$env:TEMP/a.py'],
    ['$TEMP/a.py', "[Environment]::SetEnvironmentVariable('TEMP', 'src')", 'bash', '$TEMP/a.py'],
  ];
  for (const [path, command, shell, expected] of EXPAND_TABLE) check(`expandTempVariable(${path}) in ${shell} with command "${command}" is ${expected}`, expandTempVariable(path, { command, shell, env: environment, tempDir: 'C:/Other' }) === expected);
  check('an unset variable falls back to the temp folder', expandTempVariable('$TEMP/a.py', { shell: 'bash', env: {}, tempDir: 'C:\\Fallback\\' }) === 'C:/Fallback/a.py');

  expectBlock('the default environment: a heredoc onto a repo source path', heredoc('src/tile.py'));
  expectPass('the default environment: $TEMP is the process temp folder', heredoc('$TEMP/tile.py'));
} finally {
  finish();
}
