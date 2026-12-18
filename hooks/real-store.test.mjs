// real-store (KIT-T2119): a store hit is lifted only when the lexical reading (the git root of the text before `.ai/`) and the resolved
// reading (the git root the whole path reaches, past a junction into a central data repo) both find no adopted project. Either one
// finding one, or a git call that cannot run, makes the hit stand.
// Run: node hooks/real-store.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { storeHitStands } from './lib/real-store.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const slashed = (p) => p.replace(/\\/g, '/');
const initRepo = (dir) => { mkdirSync(dir, { recursive: true }); execFileSync('git', ['init', '-q'], { cwd: dir }); };
const stands = (path, cwd) => storeHitStands({ path, from: cwd }, `echo x > ${path}`, { shell: 'bash', cwd });

const base = mkdtempSync(join(tmpdir(), 'kit-realstore-'));
try {
  const proj = join(base, 'proj');
  const data = join(base, 'data');
  const bare = join(base, 'bare');
  const backup = join(base, 'backup');
  initRepo(proj);
  initRepo(data);
  initRepo(bare);
  mkdirSync(join(data, 'store', 'tickets'), { recursive: true });
  mkdirSync(join(backup, '.ai', 'tickets'), { recursive: true });
  symlinkSync(join(data, 'store'), join(proj, '.ai'), 'junction');
  writeFileSync(join(data, 'store', 'config.yml'), 'x: 1\n');

  check('a path through a junctioned .ai of an adopted project stands (the central data repo holds no .ai of its own)', stands(slashed(join(proj, '.ai', 'tickets', 'a.md')), base) === true);
  check('the same relative path from the project folder stands', stands('.ai/tickets/a.md', proj) === true);
  check('a relative path stands when the command cd-ed away but the hook folder is the project', stands('.ai/tickets/a.md', bare) === false && storeHitStands({ path: '.ai/tickets/a.md', from: bare }, 'x', { shell: 'bash', cwd: proj }) === true);
  check('a backup copy outside every repository is lifted', stands(slashed(join(backup, '.ai', 'tickets', 'a.md')), base) === false);
  check('a store folder in a repository that never adopted the workflow is lifted', stands(slashed(join(bare, '.ai', 'tickets', 'a.md')), base) === false);
  check('a path that reaches a project through a folder link stands', (() => {
    symlinkSync(proj, join(base, 'link'), 'junction');
    return stands(slashed(join(base, 'link', '.ai', 'tickets', 'a.md')), base) === true;
  })());
  check('a hit with ambiguous quoting stands', storeHitStands({ path: '.ai/x', ambiguous: true }, 'x', { shell: 'bash', cwd: base }) === true);
  check('the source of a proven copy never stands', storeHitStands({ path: slashed(join(proj, '.ai', 'a.md')), outsideTo: 'x' }, 'x', { shell: 'bash', cwd: base }) === false);
} finally {
  rmSync(base, { recursive: true, force: true });
}

console.log(`\nreal-store: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
