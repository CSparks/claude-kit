#!/usr/bin/env node
// shell-copy-target-substitution.test.mjs — a cp or mv whose operand holds a command substitution (`$(date +%s)`) is judged on the
// operand as a whole, never on the fragments the substitution's spaces would split it into (KIT-T1709): a move of a build artefact
// to a timestamped name under target/ passes; a substitution that could land in source still stops.
// Run: node hooks/shell-copy-target-substitution.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { copyTargets, tokenize } from './lib/shell-copy-target.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
const check = (name, cond, detail = '') => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}${cond || !detail ? '' : `\n        ${detail}`}`); if (!cond) fails++; };
const hits = (command) => shellSourceWrites(command).filter((h) => !h.outsideTo).map((h) => h.path);
const passes = (command) => hits(command).length === 0;
const stops = (command) => hits(command).length > 0;

const INCIDENT = 'mv target/debug/probe.exe target/scratch-t180/probe-in-use-$(date +%s).exe';
check('the incident move: one operand holds the whole substitution', tokenize(INCIDENT.slice(3), false).tokens.length === 2, JSON.stringify(tokenize(INCIDENT.slice(3), false).tokens));
check('the incident move writes no fragment of the substitution', !copyTargets('mv', INCIDENT.slice(3)).writes.some((w) => /%s\)/.test(w)), copyTargets('mv', INCIDENT.slice(3)).writes.join(' | '));
check('the incident move passes the gate scan', passes(INCIDENT), hits(INCIDENT).join(' | '));

const BUILD_ARTEFACT_MOVES = [
  'mv target/debug/probe.exe target/scratch-t180/probe.exe',
  'cp target/debug/probe.exe target/debug/probe-run1.exe',
  'cp target/debug/probe.exe target/debug/probe-run1.exe && ./target/debug/probe-run1.exe --frames 3',
  'cp target/debug/probe.exe target/runs/probe-$(date +%s).exe',
  'cp target/debug/probe.exe "target/runs/probe-$(date +%s).exe"',
  'cp target/debug/probe.exe target/runs/probe-`date +%s`.exe',
  'cp -f target/debug/probe.exe target/runs/probe-$(date +%s).exe && ./target/runs/probe-1.exe',
];
for (const command of BUILD_ARTEFACT_MOVES) check(`build artefact under target/ passes: ${command}`, passes(command), hits(command).join(' | '));

const SOURCE_STILL_STOPS = [
  'mv target/debug/probe.exe src/p-$(date +%s).rs',
  'mv src/a.rs target/x-$(date +%s).rs',
  'cp src/a.rs target/x-$(date +%s).rs',
  'mv target/a.exe "target/$(echo ../src)/lib.rs"',
  'mv target/a.exe target/$(echo ../src)/lib.rs',
  'mv target/a.exe target/$(echo ..)/src/lib.rs',
  'cp target/a.exe target/`echo ../src`/lib.rs',
  'mv target/debug/probe.exe target/runs/p-$(echo $(date +%s)).exe',
  'mv target/a.exe target/runs/$(pwd)/lib.rs',
  'cp src/lib.rs $(echo x).rs',
  'cp src/lib.rs src/lib-$(date +%s).rs',
];
for (const command of SOURCE_STILL_STOPS) check(`source stays refused: ${command}`, stops(command));

// A write hidden inside a substitution body is never excused by the build directory around it.
const HIDDEN_IN_SUBSTITUTION = [
  'cp target/a.exe target/x-$(echo hi > src/lib.rs).exe',
  'cp target/a.exe target/x-`echo hi > src/lib.rs`.exe',
  'cp target/a.exe target/x-$(echo hi >src/lib.rs).exe',
  'cp target/a.exe target/x-$(echo a; echo b).exe',
  'cp target/a.exe target/x-$(echo a && echo b).exe',
  'cp target/a.exe target/x-$(echo a | tee src/lib.rs).exe',
  'cp target/a.exe target/x-`echo a | tee src/lib.rs`.exe',
  'cp target/a.exe "target/x-$(echo hi > src/lib.rs).exe"',
  'cp target/a.exe target/x-$(cp src/lib.rs src/b.rs).exe',
  'cp target/a.exe target/x-`cp src/lib.rs src/b.rs`.exe',
  'cp $(echo src/lib.rs) target/x.exe',
  'cp $(echo src/lib.rs) target/lib.rs',
  'cp src/lib.rs $(echo target/x.rs)',
  'cp target/a.exe $(echo src/lib.rs)',
  'cp target/a.exe `echo src/lib.rs`',
  'cp target/a.exe target/x-$(echo hi',
  'touch target/x-$(echo hi > src/lib.rs)',
  'touch target/x-`echo hi > src/lib.rs`',
  'touch $(echo src/lib.rs)',
  'echo $(echo hi > src/lib.rs)',
  'mv target/a.exe target/b.exe $(echo hi > src/lib.rs)',
];
for (const command of HIDDEN_IN_SUBSTITUTION) check(`write hidden in a substitution stays refused: ${command}`, stops(command));
check('PowerShell: a subexpression holding a redirect stays refused', shellSourceWrites('Copy-Item target/a.exe "target/x-$(Set-Content src/lib.rs 1).exe"', { shell: 'powershell' }).some((h) => !h.outsideTo));
check('PowerShell: a plain subexpression under target/ passes', !shellSourceWrites('Copy-Item target/a.exe "target/x-$(Get-Date).exe"', { shell: 'powershell' }).some((h) => !h.outsideTo));

const root = mkdtempSync(join(tmpdir(), 'sct-sub-'));
execFileSync('git', ['init', '-q'], { cwd: root });
mkdirSync(join(root, '.ai'));
const gate = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
const gateStops = (command) => {
  const r = spawnSync(process.execPath, [gate], { cwd: root, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }) });
  return r.status === 2 && /source-shell-write/.test(r.stderr);
};
check('the gate lets the incident move through', !gateStops(INCIDENT));
check('the gate lets the same move through inside builds --run', !gateStops(`builds --run "${INCIDENT}" --out target/o.txt`));
check('the gate still stops a substitution that names a directory', gateStops('mv target/a.exe "target/$(echo ../src)/lib.rs"'));
rmSync(root, { recursive: true, force: true });

process.exit(fails ? 1 : 0);
