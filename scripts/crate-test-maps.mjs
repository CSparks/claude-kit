#!/usr/bin/env node
// crate-test-maps.mjs — derives the test maps (`test-map.json`) of a rapid-game checkout's crates with the framework's own
// derivation (scripts/gate/crate-map.mjs, the one home of the rule) and writes them to a folder OUTSIDE the checkout, so the
// maps can be reviewed as files before their owner commits them. Nothing is written inside the framework checkout.
//
//   node scripts/crate-test-maps.mjs --framework <checkout> [--out <dir>] [--all] [<crate-dir>...]
//     crate dirs default to every crate under <checkout>/rust that has no test-map.json (--all: every crate)
//     --out defaults to target/crate-test-maps; each map lands at <out>/<crate path relative to the checkout>/test-map.json
//
//   generateMaps({ framework, out, crates, all }) -> [{ crate, written, sources, covered }]   the same, as a function

import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, isAbsolute, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const MAP_FILE = 'test-map.json';
const DERIVER = join('scripts', 'gate', 'crate-map.mjs');
const SKIPPED_FOLDERS = new Set(['target', 'node_modules', '.git']);
const DEFAULT_OUT = join('target', 'crate-test-maps');
const posix = (p) => p.replace(/\\/g, '/');
const inside = (parent, child) => {
  const rel = relative(resolve(parent), resolve(child));
  return rel === '' || (!rel.startsWith('..') && !isAbsolute(rel));
};

/** Every folder below `dir` that holds a Cargo.toml and a src folder. */
function cratesBelow(dir) {
  const found = [];
  const walk = (folder) => {
    if (existsSync(join(folder, 'Cargo.toml')) && existsSync(join(folder, 'src'))) found.push(folder);
    for (const entry of readdirSync(folder, { withFileTypes: true })) {
      if (entry.isDirectory() && !SKIPPED_FOLDERS.has(entry.name)) walk(join(folder, entry.name));
    }
  };
  walk(dir);
  return found.sort();
}

function countSources(crate) {
  let count = 0;
  const walk = (folder) => {
    for (const entry of readdirSync(folder, { withFileTypes: true })) {
      if (entry.isDirectory()) walk(join(folder, entry.name));
      else if (entry.name.endsWith('.rs')) count += 1;
    }
  };
  walk(join(crate, 'src'));
  return count;
}

export async function generateMaps({ framework, out = DEFAULT_OUT, crates = [], all = false }) {
  const root = resolve(framework);
  if (inside(root, out)) throw new Error(`the output folder ${resolve(out)} is inside the framework checkout ${root}: nothing is written there`);
  const deriver = join(root, DERIVER);
  if (!existsSync(deriver)) throw new Error(`${deriver} not found: the checkout has no crate-map script`);
  const { mapFor } = await import(pathToFileURL(deriver).href);
  const chosen = (crates.length ? crates.map((c) => resolve(c)) : cratesBelow(join(root, 'rust'))).filter((c) => crates.length || all || !existsSync(join(c, MAP_FILE)));
  return chosen.map((crate) => {
    const text = mapFor(crate);
    const target = join(resolve(out), relative(root, crate), MAP_FILE);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, text);
    return { crate: posix(relative(root, crate)), written: target, sources: countSources(crate), covered: Object.keys(JSON.parse(text).covers).length };
  });
}

async function main(argv) {
  const value = (flag) => argv[argv.indexOf(flag) + 1];
  const framework = argv.includes('--framework') ? value('--framework') : '';
  if (!framework) {
    console.error('usage: node scripts/crate-test-maps.mjs --framework <checkout> [--out <dir>] [--all] [<crate-dir>...]');
    return 1;
  }
  const flagValues = new Set(['--framework', '--out'].map((f) => argv.indexOf(f) + 1).filter((i) => i > 0));
  const crates = argv.filter((a, i) => !a.startsWith('--') && !flagValues.has(i));
  const rows = await generateMaps({ framework, out: argv.includes('--out') ? value('--out') : DEFAULT_OUT, crates, all: argv.includes('--all') });
  for (const row of rows) console.log(`${row.crate}: ${row.covered} of ${row.sources} source files mapped -> ${row.written}`);
  console.log(`${rows.length} map(s) written outside the checkout; review them, then copy each into its crate.`);
  return 0;
}

if (fileURLToPath(import.meta.url) === resolve(process.argv[1])) process.exit(await main(process.argv.slice(2)).catch((e) => { console.error(e.message); return 1; }));
