#!/usr/bin/env node
// source-shell-gate-builds-run-quoted-path.test.mjs — KIT-T1666: `builds --run "<command>"` whose command quotes a path with a
// space in escaped double quotes (a CMake under Program Files) is one --run word, so the launcher check passes it, and the
// quoted command is still judged as itself (a source write inside it is refused). The tokenizer reads `\"` inside double quotes
// as bash does.
// Run: node hooks/source-shell-gate-builds-run-quoted-path.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import './lib/under-test.mjs';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { dequoted, shellTokens } from './lib/shell-segments.mjs';

const root = mkdtempSync(join(tmpdir(), 'sgbrq-'));
execFileSync('git', ['init', '-q'], { cwd: root });
mkdirSync(join(root, '.ai'));
const gate = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
let fails = 0;
const check = (name, cond) => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}`); if (!cond) fails++; };
const verdict = (command) => {
  const r = spawnSync(process.execPath, [gate], { cwd: root, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }) });
  return { blocked: r.status === 2 && /source-shell-write/.test(r.stderr), text: r.stderr };
};

const CMAKE = '\\"/c/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe\\"';
const INCIDENT = `builds --run "${CMAKE} --build build --config Debug --target GrooveGrid_Tests" --out target/b.txt --timeout 170 --tool-timeout 180`;

const tokens = shellTokens(INCIDENT);
check('the escaped-quoted command is one token after --run', tokens[1] === '--run' && tokens[3] === '--out');
check('dequoted reads the inner escaped quotes as quotes', dequoted(tokens[2]).startsWith('"/c/Program Files (x86)/') && dequoted(tokens[2]).includes('cmake.exe" --build build'));
const incident = verdict(INCIDENT);
check('the incident call passes the gate', !incident.blocked);
check('it is no longer refused as "Files is not one of them"', !/is not one of them/.test(incident.text));
check('control: a source write inside such a quoted command is still refused', verdict(`builds --run "${CMAKE} --build build && echo x > src/hand.cpp" --out target/b.txt`).blocked);
check('control: a bare word after the quoted command is still refused', verdict(`builds --run "${CMAKE} --build build" stray --out target/b.txt`).blocked);
check('control: a single-quoted span keeps a backslash as text', dequoted("'a\\\"b'") === 'a\\"b');

console.log(fails ? `\nsource-shell-gate-builds-run-quoted-path: ${fails} failed` : '\nsource-shell-gate-builds-run-quoted-path: all passed');
process.exit(fails ? 1 : 0);
