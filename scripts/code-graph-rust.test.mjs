#!/usr/bin/env node
// Tests for Rust import resolution in code-graph (KIT-T1627): a two-crate workspace fixture covers
// `mod x;` and `#[path]`, crate/self/super paths, multi-line braced `use`, an inline `mod tests`,
// qualified paths in code, other workspace crates (renamed too) and one level of `pub use`.
// Run: node scripts/code-graph-rust.test.mjs

import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildGraph, importersOf } from './code-graph.mjs';
import { expandUse, rustImports, toFileLevel } from './code-graph-rust-extract.mjs';

let pass = 0;
let fail = 0;
function ok(name, cond) {
  if (cond) { pass++; console.log('  ok    ' + name); } else { fail++; console.log('  FAIL  ' + name); }
}
const same = (a, b) => JSON.stringify([...a].sort()) === JSON.stringify([...b].sort());

ok('expandUse: nested braces, self and alias', same(
  expandUse('a::{b, c::{d as e, self}}').map((u) => u.path), ['a::b', 'a::c::d', 'a::c']));
ok('toFileLevel: super inside one inline module is the file itself', toFileLevel('super::x', 1) === 'self::x');
ok('toFileLevel: self inside an inline module stays in the file', toFileLevel('self::x', 1) === null);
ok('toFileLevel: a bare path inside an inline module is a crate', toFileLevel('serde::de', 1) === '::serde::de');
const ex = rustImports('// use crate::gone;\nconst S: &str = "crate::gone";\npub use a::{b as c, d::*};\nmod e;\n');
ok('rustImports: comments and strings are not paths', !ex.imports.includes('crate::gone') && !ex.paths.includes('crate::gone'));
ok('rustImports: pub use records re-exports by alias and glob', same(ex.reexports.map((r) => r.name), ['c', '*']));
ok('rustImports: a module declaration is its own spec', ex.imports.includes('mod e'));

const root = mkdtempSync(join(tmpdir(), 'kit-cg-rust-'));
const put = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
put('Cargo.toml', '[workspace]\nmembers = ["crates/town", "crates/app"]\n');
put('crates/town/Cargo.toml', '[package]\nname = "rg-town"\nversion = "0.1.0"\n');
put('crates/town/src/lib.rs', 'pub mod ring;\npub mod shapes;\npub mod trailer;\nmod blocks;\npub use ring::Strip;\npub use shapes::*;\n');
put('crates/town/src/ring.rs', 'use std::fmt;\npub struct Strip;\npub fn ring() {}\n#[cfg(test)]\nmod tests {\n    use super::*;\n}\n');
put('crates/town/src/shapes.rs', '// use crate::blocks;\npub fn area() -> f32 { f32::MAX }\n');
put('crates/town/src/trailer.rs', 'mod lay;\n');
put('crates/town/src/trailer/lay.rs', 'use crate::{\n    ring::{ring, Strip},\n};\nuse super::super::blocks;\n');
put('crates/town/src/blocks.rs', 'pub fn split() { crate::shapes::area(); }\n');
put('crates/town/tests/geo.rs', '#[path = "geo/fixture.rs"]\nmod fixture;\n#[path = "geo/report.rs"]\nmod report;\n');
put('crates/town/tests/geo/fixture.rs', 'pub fn built() {}\n');
put('crates/town/tests/geo/report.rs', 'use super::fixture::built;\n');
put('crates/app/Cargo.toml', '[package]\nname = "app"\n\n[dependencies]\nrg-town = { path = "../town" }\ntown2 = { package = "rg-town", path = "../town" }\n');
put('crates/app/src/main.rs', 'use rg_town::Strip;\nuse town2::area;\nfn main() { rg_town::trailer::go(); }\n');
put('tool.py', 'import os\n');
put('web/a.ts', "import C from './C.vue';\n");
put('web/C.vue', '<template></template>\n');
put('web/D.vue', '<template></template>\n');

const g = await buildGraph(root);
const T = 'crates/town/src/';
ok('importers-of ring.rs: the declaring lib.rs, a braced crate:: use, a pub use re-export',
  same(importersOf(g, T + 'ring.rs'), [T + 'lib.rs', T + 'trailer/lay.rs', 'crates/app/src/main.rs']));
ok('use super::* inside mod tests is no import of the parent module', !importersOf(g, T + 'lib.rs').includes(T + 'ring.rs'));
ok('mod lay; from trailer.rs resolves into trailer/', same(importersOf(g, T + 'trailer/lay.rs'), [T + 'trailer.rs']));
ok('super::super:: and a qualified path in code both resolve; a commented path does not',
  same(importersOf(g, T + 'blocks.rs'), [T + 'lib.rs', T + 'trailer/lay.rs']));
ok('a renamed dependency through a glob re-export, and crate:: in code',
  same(importersOf(g, T + 'shapes.rs'), [T + 'lib.rs', T + 'blocks.rs', 'crates/app/src/main.rs']));
ok('another workspace crate by package name, in code', importersOf(g, T + 'trailer.rs').includes('crates/app/src/main.rs'));
ok('#[path] modules: super:: from a path-declared module reaches its sibling',
  same(importersOf(g, 'crates/town/tests/geo/fixture.rs'), ['crates/town/tests/geo.rs', 'crates/town/tests/geo/report.rs']));
ok('a std path stays an external node', g.edges.some((e) => e.from === T + 'ring.rs' && e.to === 'std::fmt' && e.external));
ok('no file imports itself', g.edges.every((e) => e.from !== e.to));
ok('an in-crate path that stays in its own file is no external node',
  !g.edges.some((e) => e.external && /^(?:crate|self|super)\b|^mod /.test(e.to)));

const CLI = fileURLToPath(new URL('./code-graph.mjs', import.meta.url));
const cg = (args) => spawnSync(process.execPath, [CLI, root, ...args], { cwd: root, encoding: 'utf8' });
const py = cg(['--query', 'importers-of', 'tool.py']);
ok('importers-of a file whose imports are not resolved warns and exits non-zero',
  py.status === 1 && /IMPORTS-NOT-RESOLVED/.test(py.stderr));
const vue = cg(['--query', 'importers-of', 'web/D.vue']);
ok('a component file reached by relative imports is a clean exit 0 with no importers', vue.status === 0 && !vue.stderr);
ok('a relative import reaches a component file', importersOf(g, 'web/C.vue').includes('web/a.ts'));
const rs = cg(['--query', 'importers-of', 'crates/app/src/main.rs']);
ok('importers-of a Rust file with no importers is a clean exit 0 (negative control)', rs.status === 0 && !rs.stderr);

rmSync(root, { recursive: true, force: true });
console.log(`\ncode-graph-rust: ${pass} passed, ${fail} failed`);
process.exitCode = fail ? 1 : 0;
