// source-shell-gate-heredoc-cwd (KIT-T1970): the gate judges a hit of a command that feeds a heredoc into python in the directory
// of the segment that holds it, whatever `cd` stands before or after the heredoc and whatever the cut-out body does to the segment
// count; a `cd` written inside a python body moves nothing. Run: node hooks/source-shell-gate-heredoc-cwd.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import '../lib/under-test.mjs';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HOOK = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
const BLOCKED = 2;
let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}${detail ? `\n        ${detail}` : ''}`); }
};

const repo = mkdtempSync(join(tmpdir(), 'kit-heredoccwd-repo-'));
const gate = (command) => {
  const r = spawnSync(process.execPath, [HOOK], { cwd: repo, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  return { code: r.status, text: `${r.stdout || ''}${r.stderr || ''}`.trim().slice(0, 300) };
};
const WRITE = "open('o.rs', 'w').write('x')";
const body = (code) => `python - <<'EOF'\n${code}\nEOF`;

try {
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'), { recursive: true });
  mkdirSync(join(repo, 'src'), { recursive: true });
  mkdirSync(join(repo, 'target', 'x'), { recursive: true });
  writeFileSync(join(repo, '.gitignore'), 'target/\n');
  writeFileSync(join(repo, 'src', 'a.rs'), 'fn a() {}\n');

  const PASSES = [
    ['the code runs in build output; a cd into source comes after the heredoc', `cd target/x && ${body(WRITE)}\ncd ../../src`],
    ['a substitution in an unquoted body runs in build output; a cd into source follows', `cd target/x && python - <<EOF\nprint("$(touch o.rs)")\nEOF\ncd ../../src`],
    ['a cd written in the python body moves nothing', `cd target/x && ${body('cd ../../src')}\ncd ../../src`],
    ['the code of a pipe runs in build output; a cd into source comes after it', `cd target/x && echo "${WRITE}" | python -\ncd ../../src`],
    ['a nested substitution in an unquoted body runs in build output; a cd into source follows', `cd target/x && python - <<EOF\nprint("$(echo $(touch o.rs))")\nEOF\ncd ../../src`],
  ];
  for (const [name, command] of PASSES) { const r = gate(command); check(`passes: ${name}`, r.code === 0, r.text); }

  const BLOCKS = [
    ['the code runs in source; a cd into build output comes after the heredoc', `cd src && ${body(WRITE)}\ncd ../target/x`],
    ['a substitution in an unquoted body runs in source; a cd into build output follows', `cd src && python - <<EOF\nprint("$(touch o.rs)")\nEOF\ncd ../target/x`],
    ['a command after the heredoc is judged in the directory of its own segment', `cd target/x && ${body('print(1)')}\ncd ../../src\ntouch o.rs`],
    ['a command before the heredoc is judged in the directory before it', `cd src\ntouch o.rs\ncd ../target/x && ${body('print(1)')}`],
    ['the code of a second heredoc is judged in every heredoc directory', `cd target/x && ${body('print(1)')}\ncd ../../src && ${body(WRITE)}`],
    ['the code of a pipe runs in source; a cd into build output comes after it', `cd src && echo "${WRITE}" | python -\ncd ../target/x`],
    ['the code of a second pipe is judged in every pipe directory', `cd target/x && echo 1 | python -\ncd ../../src && echo "${WRITE}" | python -`],
    ['a pipe into a wrapped interpreter is judged in every segment directory', `cd src && echo "${WRITE}" | sudo python -\ncd ../target/x`],
    ['an interpreter in a loop that reads the pipe is judged in every segment directory', `cd src && echo "${WRITE}" | while read l; do python -; done\ncd ../target/x`],
    ['a nested substitution in an unquoted body runs in source; a cd into build output follows', `cd src && python - <<EOF\nprint("$(echo $(touch o.rs))")\nEOF\ncd ../target/x`],
  ];
  for (const [name, command] of BLOCKS) { const r = gate(command); check(`blocks: ${name}`, r.code === BLOCKED, r.text); }
} finally {
  rmSync(repo, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-heredoc-cwd: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
