#!/usr/bin/env node
// source-shell-gate-asked-prose.test.mjs — KIT-T1895: `asked answer <id> "<prose>"` is a kit verb whose quoted text is data, so
// a copy or move word inside it ("a copy of/any.rs") is no hand source write. A real write beside or behind it is still refused.
// Run: node hooks/source-shell-gate-asked-prose.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import '../lib/under-test.mjs';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = mkdtempSync(join(tmpdir(), 'sgap-'));
execFileSync('git', ['init', '-q'], { cwd: root });
mkdirSync(join(root, '.ai'));
const gate = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
let fails = 0;
const check = (name, cond) => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}`); if (!cond) fails++; };
const blocked = (command) => {
  const r = spawnSync(process.execPath, [gate], { cwd: root, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }) });
  return r.status === 2 && /source-shell-write/.test(r.stderr);
};

check('asked answer with "copy of/any.rs" in its text passes', !blocked('asked answer ab12cd "Use a copy of/any.rs for the fixture, then mv it."'));
check('asked answer with a single-quoted cp and install passes', !blocked("asked answer ab12cd 'run cp a.rs b.rs and install it'"));
check('asked dismiss with copy prose passes', !blocked('asked dismiss ab12cd "a copy of/any.rs is not a question"'));
check('control: a redirect from asked into a source file is refused', blocked('asked answer ab12cd "ok" > src/hand.rs'));
check('control: a cp chained after asked is refused', blocked('asked answer ab12cd "ok" && cp a.txt src/hand.rs'));
check('control: a quoted cp in a non-kit command is still refused', blocked('bash -c "cp a.txt src/hand.rs"'));

console.log(fails ? `\nsource-shell-gate-asked-prose: ${fails} failed` : '\nsource-shell-gate-asked-prose: all passed');
process.exit(fails ? 1 : 0);
