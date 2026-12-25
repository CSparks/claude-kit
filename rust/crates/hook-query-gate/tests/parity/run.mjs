// Runs hooks/legacy/query-gate.mjs on every case, one hook process each, and writes what it ended with.
//   node run.mjs <setup.json> <out.json>
import { spawn } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import cases from './cases.mjs';

const HOOK = fileURLToPath(new URL('../../../../../hooks/legacy/query-gate.mjs', import.meta.url));
const AT_ONCE = 4;
const [, , setupFile, outFile] = process.argv;
const { folders, env } = JSON.parse(readFileSync(setupFile, 'utf8'));
const listed = JSON.parse(readFileSync(new URL('./differences.json', import.meta.url), 'utf8'));

const all = [...cases(folders), ...listed.map((d) => ({ c: d.command, t: d.tool }))];

const run = (row) => new Promise((done) => {
  const cwd = row.in ?? folders.repo;
  const payload = { hook_event_name: 'PreToolUse', tool_name: row.t, tool_input: row.i ?? { command: row.c } };
  const child = spawn(process.execPath, [HOOK], { cwd, env, stdio: ['pipe', 'ignore', 'pipe'] });
  const error = [];
  child.stderr.on('data', (chunk) => error.push(chunk));
  child.on('close', (code) => done({ payload, cwd, code, stderr: Buffer.concat(error).toString('utf8') }));
  child.stdin.end(JSON.stringify(payload));
});

const rows = new Array(all.length);
let next = 0;
await Promise.all(Array.from({ length: AT_ONCE }, async () => {
  while (next < all.length) {
    const at = next++;
    rows[at] = await run(all[at]);
  }
}));
writeFileSync(outFile, JSON.stringify(rows));
