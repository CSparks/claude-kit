#!/usr/bin/env node
// source-shell-gate-brace-copy.test.mjs — a cp or mv written with bash braces is judged by its expanded operands (KIT-T1685):
// `cp src/{a,b}.rs target/x/` copies FROM source into build output and passes; a brace copy or move INTO source still blocks,
// and a brace word the parser cannot expand exactly (a glob destination, a nested group) stays refused. A glob source is judged
// by where it lands (KIT-T1890), so a brace-and-glob read from source into build output passes.
// Run: node hooks/source-shell-gate-brace-copy.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expandBraces } from './lib/shell-copy-target.mjs';

const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}${detail ? `\n        ${detail}` : ''}`); }
};

const repo = mkdtempSync(join(tmpdir(), 'kit-bracecopy-repo-'));
const gate = (command) => {
  const r = spawnSync(process.execPath, [HOOK], { cwd: repo, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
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

  check('expandBraces expands each group as bash does', expandBraces('src/{a,b}.rs target/x/') === 'src/a.rs src/b.rs target/x/' && expandBraces('-p a/{x,y}/{1,2}.rs d/') === '-p a/x/1.rs a/x/2.rs a/y/1.rs a/y/2.rs d/');
  check('expandBraces leaves a quoted text, a nested group and a lone brace alone', expandBraces('"src/{a,b}.rs" d/') === '"src/{a,b}.rs" d/' && expandBraces('src/{a,{b,c}}.rs d/') === 'src/{a,{b,c}}.rs d/' && expandBraces('src/{a}.rs d/') === 'src/{a}.rs d/');

  const FROM_SOURCE = [
    ['the incident: cp src/{a,b}.rs target/x/', 'cp src/{a,b}.rs target/x/'],
    ['a brace copy into build output with -t', 'cp -t target/x src/{a,b}.rs'],
    ['a brace move out of source into build output', 'mv src/{a,b}.rs target/x/'],
    ['control: the same copy without braces', 'cp src/a.rs src/b.rs target/x/'],
    ['a brace word with a glob beside it, read from source into build output', 'cp src/{a,b}*.rs target/x/'],
  ];
  for (const [name, command] of FROM_SOURCE) check(`passes: ${name}`, gate(command).code === 0, gate(command).text.trim());

  const INTO_SOURCE = [
    ['a brace copy from build output into source', 'cp target/x/{a,b}.rs src/'],
    ['a brace copy whose expanded destination is source', 'cp target/x/a.rs src/{a,b}.rs'],
    ['a brace move that renames inside source (mv src/a.rs src/b.rs)', 'mv src/{a,b}.rs'],
    ['a brace word with a glob beside it, copied from build output into source', 'cp target/x/{a,b}*.rs src/'],
    ['a brace word with a glob beside it as the destination stays refused (no exact operands)', 'cp target/x/a.rs src/{a,b}*.rs'],
    ['a nested brace group stays unproven and refused', 'cp src/{a,{b,c}}.rs target/x/'],
  ];
  for (const [name, command] of INTO_SOURCE) check(`blocks: ${name}`, gate(command).code === 2, gate(command).text.trim().slice(0, 300));
} finally {
  rmSync(repo, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-brace-copy: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
