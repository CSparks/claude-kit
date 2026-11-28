#!/usr/bin/env node
// Tests for code-graph from an outer repo root (KIT-T1630): files inside the framework submodule
// q code searches are indexed once, and an outer crate's `{ workspace = true }` dependency whose
// workspace path points into the submodule resolves there, not to a same-named crate elsewhere.
// Run: node scripts/code-graph-submodule.test.mjs

import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { execFileSync, spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildGraph, importersOf } from './code-graph.mjs';

let pass = 0;
let fail = 0;
function ok(name, cond) {
  if (cond) { pass++; console.log('  ok    ' + name); } else { fail++; console.log('  FAIL  ' + name); }
}

const root = mkdtempSync(join(tmpdir(), 'kit-cg-sub-'));
const put = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
const git = (cwd, args) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', ...args], { cwd, stdio: 'ignore' });

put('rapid-game/rust/rg-town/Cargo.toml', '[package]\nname = "rg-town"\n');
put('rapid-game/rust/rg-town/src/lib.rs', 'pub mod ring;\n');
put('rapid-game/rust/rg-town/src/ring.rs', 'pub struct Strip;\n');
git(join(root, 'rapid-game'), ['init', '-q']);
git(join(root, 'rapid-game'), ['add', '-A']);
git(join(root, 'rapid-game'), ['commit', '-qm', 'framework']);

put('.gitmodules', '[submodule "rapid-game"]\n\tpath = rapid-game\n\turl = ../rapid-game\n');
put('Cargo.toml', '[workspace]\nmembers = ["crates/app"]\nexclude = ["rapid-game"]\n\n[workspace.dependencies]\nrg-town = { path = "rapid-game/rust/rg-town" }\n');
put('crates/app/Cargo.toml', '[package]\nname = "app"\n\n[dependencies]\nrg-town = { workspace = true }\n');
put('crates/app/src/main.rs', 'use rg_town::ring::Strip;\nfn main() {}\n');
put('zz-old/rg-town/Cargo.toml', '[package]\nname = "rg-town"\n');
put('zz-old/rg-town/src/lib.rs', 'pub mod ring;\n');
put('zz-old/rg-town/src/ring.rs', 'pub struct Strip;\n');
git(root, ['init', '-q']);
git(root, ['add', '-A']);

const g = await buildGraph(root);
const SUB_RING = 'rapid-game/rust/rg-town/src/ring.rs';
ok('a file inside the framework submodule is indexed from the outer root, once',
  g.files.filter((f) => f.path === SUB_RING).length === 1);
ok('an outer crate importing through a workspace path dependency reaches the submodule crate',
  importersOf(g, SUB_RING).includes('crates/app/src/main.rs'));
ok('the dependency path wins over a same-named crate elsewhere in the repo',
  !importersOf(g, 'zz-old/rg-town/src/ring.rs').includes('crates/app/src/main.rs'));

const CLI = fileURLToPath(new URL('./code-graph.mjs', import.meta.url));
const run = spawnSync(process.execPath, [CLI, root, '--query', 'importers-of', SUB_RING], { cwd: root, encoding: 'utf8' });
ok('importers-of a submodule path from the outer root answers with exit 0',
  run.status === 0 && /crates\/app\/src\/main\.rs/.test(run.stdout) && !/PATH-NOT-INDEXED/.test(run.stderr));

rmSync(root, { recursive: true, force: true });
console.log(`\ncode-graph-submodule: ${pass} passed, ${fail} failed`);
process.exitCode = fail ? 1 : 0;
