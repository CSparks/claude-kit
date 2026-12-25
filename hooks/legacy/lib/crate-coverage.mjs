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
//
// A file a crate embeds (crate-embeds.mjs) touches that crate, map or none: the commit is refused until its message names
// the crate in `[tested: <crate>, ...]`, written after running its targeted test (KIT-T2259). The same escape and exclusions apply.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { embeddedChanges, targetedTest } from './crate-embeds.mjs';
import { changedSurfaces, publicFunctionality } from '../../lib/doc-tree-gates.mjs';

export const MAP_FILE = 'test-map.json';
const TEST_FILE = /(?:^|\/)tests\.rs$|_tests\.rs$/;
const NO_TEST_ESCAPE = /\[no-test:\s*[^\]\s][^\]]*\]/i;
const TESTED_TAG = /\[tested:([^\]]*)\]/gi;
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

const testedCrates = (message) => new Set([...message.matchAll(TESTED_TAG)].flatMap((m) => m[1].split(/[\s,]+/)));

// The targeted runs for an embedding file: its map's existing covering tests, else its own module's.
function embedderRuns(root, { crate, name, embedder, doc }) {
  if (doc) return [`cargo test -p ${name} --doc`];
  const rel = crate ? embedder.slice(crate.length + 1) : embedder;
  const map = readMap(root, crate);
  const listed = map ? coveringTests(map, rel).filter((test) => existsSync(join(root, crate, test))) : [];
  return [...new Set((listed.length ? listed : [rel]).map((test) => targetedTest(name, test)))];
}

function untestedEmbeds({ root, files, git, message }) {
  const tested = testedCrates(message);
  const untested = embeddedChanges({ root, files, git }).filter((e) => !tested.has(e.name));
  if (!untested.length) return null;
  const crates = [...new Set(untested.map((e) => e.name))];
  const runs = [...new Set(untested.flatMap((e) => embedderRuns(root, e)))];
  return [
    'this commit changes files that Rust source embeds, so the embedding crate is touched too:',
    ...untested.slice(0, SHOWN_FILES).map((e) => `  ${e.file}  is embedded by ${e.embedder} (crate ${e.name})`),
    ...(untested.length > SHOWN_FILES ? [`  +${untested.length - SHOWN_FILES} more`] : []),
    'Run the tests of the embedding crate:',
    ...runs.slice(0, SHOWN_FILES).map((run) => `  ${run}`),
    ...(runs.length > SHOWN_FILES ? [`  +${runs.length - SHOWN_FILES} more`] : []),
    `then say so in the message: [tested: ${crates.join(', ')}]`,
    'A change that needs no test says so instead: [no-test: <reason>].',
  ].join('\n');
}

function uncoveredFunctionality({ root, files, mode, git }) {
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

export function crateCoverageViolation({ root, changed, mode, git, message = '', isExcluded = () => false }) {
  if (NO_TEST_ESCAPE.test(message)) return null;
  const files = changed.map((f) => f.replace(/\\/g, '/')).filter((f) => !isExcluded(f));
  const sources = files.filter((f) => f.endsWith('.rs') && !TEST_FILE.test(f));
  const problems = [uncoveredFunctionality({ root, files: sources, mode, git }), untestedEmbeds({ root, files, git, message })];
  return problems.filter(Boolean).join('\n\n') || null;
}
