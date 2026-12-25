#!/usr/bin/env node
// source-shell-gate-powershell-params.test.mjs — PowerShell named parameters are read as PowerShell reads them (KIT-T1845, KIT-T1688):
// `-LiteralPath` on Move-Item or Copy-Item is no `-L` option glued to a path, so a move inside .git is no source write and a block
// names the real operand. A Move-Item or Copy-Item that writes a real source file, or whose source is a variable nothing resolves,
// still blocks unless both ends lie under .git.
// Run: node hooks/source-shell-gate-powershell-params.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isPathParameter, parameterOf } from './lib/powershell-parameter.mjs';
import { copyTargets } from './lib/shell-copy-target.mjs';

const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}${detail ? `\n        ${detail}` : ''}`); }
};

const repo = mkdtempSync(join(tmpdir(), 'kit-psparams-repo-'));
const gate = (command) => {
  const r = spawnSync(process.execPath, [HOOK], { cwd: repo, input: JSON.stringify({ session_id: 'S1', tool_name: 'PowerShell', tool_input: { command } }), encoding: 'utf8' });
  return { code: r.status, text: `${r.stdout || ''}${r.stderr || ''}` };
};

try {
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'), { recursive: true });
  mkdirSync(join(repo, 'src'), { recursive: true });
  mkdirSync(join(repo, 'target', 'x'), { recursive: true });
  writeFileSync(join(repo, '.gitignore'), 'target/\n');
  writeFileSync(join(repo, 'src', 'a.rs'), 'fn a() {}\n');
  writeFileSync(join(repo, 'src', 'b.rs'), 'fn b() {}\n');
  writeFileSync(join(repo, 'target', 'x', 'a.rs'), 'fn a() {}\n');

  check('unit: parameterOf reads a name and its colon value', JSON.stringify(parameterOf('-LiteralPath')) === '{"name":"literalpath","value":null}' && parameterOf('-Path:x/y').value === 'x/y' && parameterOf('-Confirm:$false').value === '$false' && parameterOf('src/a.rs') === null);
  check('unit: -Path, -LiteralPath, -LP and -PSPath are path parameters, -Destination and -Force are not', ['path', 'literalpath', 'lp', 'pspath'].every(isPathParameter) && !isPathParameter('destination') && !isPathParameter('force'));
  check('unit: -LiteralPath names the source of a Move-Item and -Destination its landing', JSON.stringify(copyTargets('Move-Item', '-LiteralPath .git/index.lock -Destination .git/x.bak').proven?.sources) === '[".git/index.lock"]');
  check('unit: an unproven call lists its operands and the value after a colon, never a suffix of a parameter name', (() => { const w = copyTargets('Copy-Item', '-LiteralPath a.rs -Destination b/* -Exclude:c.rs').writes; return !w.some((p) => /iteralPath|estination/.test(p)) && w.includes('a.rs') && w.includes('c.rs'); })());

  const PASSES = [
    ['the incident: Move-Item -LiteralPath inside .git', 'Move-Item -LiteralPath .git/index.lock -Destination .git/index.lock.bak'],
    ['the same with -Path', 'Move-Item -Path .git/index.lock -Destination .git/index.lock.bak'],
    ['a variable set to the .git file, a literal destination', "$l = '.git/index.lock'; Move-Item -LiteralPath $l -Destination '.git/index.lock.bak' -Force"],
    ['a colon form: -LiteralPath:.git/index.lock', 'Move-Item -LiteralPath:.git/index.lock -Destination:.git/index.lock.bak'],
    ['a copy out of source into build output with -LiteralPath', 'Copy-Item -LiteralPath src/a.rs -Destination target/x/a.rs'],
  ];
  for (const [name, command] of PASSES) { const r = gate(command); check(`passes: ${name}`, r.code === 0, r.text.trim().slice(0, 300)); }

  const BLOCKS = [
    ['a move into source with -LiteralPath', 'Move-Item -LiteralPath target/x/a.rs -Destination src/a.rs'],
    ['a copy over source with -LiteralPath', 'Copy-Item -LiteralPath target/x/a.rs -Destination src/b.rs'],
    ['a move from .git into source', 'Move-Item -LiteralPath .git/index.lock -Destination src/a.rs'],
    ['a move whose source is a variable nothing resolves, into .git', 'Move-Item -LiteralPath $unknown -Destination .git/index.lock.bak'],
    ['a glob destination in source stays unproven and refused', 'Move-Item -LiteralPath target/x/a.rs -Destination src/*.rs'],
    ['an unknown parameter keeps the strict shape closed', 'Copy-Item -LiteralPath target/x/a.rs -Destination src/a.rs -Exclude:nothing'],
  ];
  for (const [name, command] of BLOCKS) { const r = gate(command); check(`blocks: ${name}`, r.code === 2, r.text.trim().slice(0, 300)); }

  const named = gate('Move-Item -LiteralPath target/x/a.rs -Destination src/*.rs');
  check('a block names a real operand, never a piece of a parameter name', named.code === 2 && !/iteralPath|teralPath|estination\/any/.test(named.text) && /src\//.test(named.text), named.text.trim().slice(0, 400));
} finally {
  rmSync(repo, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-powershell-params: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
