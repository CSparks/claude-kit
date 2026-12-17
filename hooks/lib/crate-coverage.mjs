// crate-coverage.mjs — new public Rust functionality needs a covering test in its crate's map (KIT-T2025, part 2).
// A crate that keeps a `test-map.json` (source file -> covering test files; written by the framework's
// scripts/gate/crate-map.mjs, read by its pre-push gate) is held to it at commit time.
//
//   crateCoverageViolation({ root, changed, mode, git, message, isExcluded }) -> string | null
//     changed: the commit's repo-relative paths; mode, git: as changedSurfaces (doc-tree-gates.mjs) reads them
//     message: the commit message text; `[no-test: <reason>]` lifts the check
//     isExcluded(file): the `crate-test-coverage` path exclusions
//
// Functionality = a public fn, struct, enum, trait or union, or an impl header, that the commit adds or changes outside the
// test module, in a public module of a crate that has a map. It is covered when the map's entry for that file (`covers`
// plus `extra`) names a test file that exists; a file the map does not list is refused until the map is regenerated and staged.
// A crate with no map is not judged.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { changedSurfaces, publicFunctionality } from './doc-tree-gates.mjs';

export const MAP_FILE = 'test-map.json';
const TEST_FILE = /(?:^|\/)tests\.rs$|_tests\.rs$/;
const NO_TEST_ESCAPE = /\[no-test:\s*[^\]\s][^\]]*\]/i;
const SHOWN_FILES = 6;

const declarations = (text) => new Set(publicFunctionality(text).split('\n').filter(Boolean));
const grown = (before, after) => {
  const had = declarations(before);
  return [...declarations(after)].some((decl) => !had.has(decl));
};

function readMap(root, crate) {
  try {
    return JSON.parse(readFileSync(join(root, crate, MAP_FILE), 'utf8'));
  } catch {
    return null;
  }
}

const coveringTests = (map, rel) => [...(map.covers?.[rel] ?? []), ...(map.extra?.[rel] ?? [])];

export function crateCoverageViolation({ root, changed, mode, git, message = '', isExcluded = () => false }) {
  if (NO_TEST_ESCAPE.test(message)) return null;
  const files = changed.map((f) => f.replace(/\\/g, '/')).filter((f) => f.endsWith('.rs') && !TEST_FILE.test(f) && !isExcluded(f));
  const bare = [];
  for (const { crate, file } of changedSurfaces(root, files, mode, git, grown)) {
    const map = readMap(root, crate);
    if (!map) continue;
    const rel = crate ? file.slice(crate.length + 1) : file;
    const tests = coveringTests(map, rel);
    if (!tests.some((test) => existsSync(join(root, crate, test)))) bare.push({ crate, file, listed: tests.length > 0 });
  }
  if (!bare.length) return null;
  const crates = [...new Set(bare.map((b) => b.crate || '.'))];
  return [
    `this commit adds public functionality with no covering test in its crate's map (${MAP_FILE}):`,
    ...bare.slice(0, SHOWN_FILES).map((b) => `  ${b.file}  ${b.listed ? '(the map lists tests that no longer exist)' : '(no map entry)'}`),
    ...(bare.length > SHOWN_FILES ? [`  +${bare.length - SHOWN_FILES} more`] : []),
    'Add a test that covers it (a #[cfg(test)] module in the file, <file>_tests.rs beside it, or a tests/<name>.rs naming the module),',
    `then regenerate the map and stage it: ${crates.map((c) => `node scripts/gate/crate-map.mjs ${c}`).join(' && ')}`,
    'A change that needs no test says so in the message: [no-test: <reason>].',
  ].join('\n');
}
