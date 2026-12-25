#!/usr/bin/env node
// crate-embeds.test.mjs — a committed file that Rust source embeds touches the embedding crate (KIT-T2259).
// Run: node hooks/crate-embeds.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { git as run } from '../lib.mjs';
import { crateCoverageViolation } from './lib/crate-coverage.mjs';
import { targetedTest } from './lib/crate-embeds.mjs';
import { adopted, cleanup, git, hook, identify, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('crate-embeds');
const FINISHES = 'crates/game/assets/tuning/finishes.json';
const PLAIN = 'crates/game/assets/tuning/plain.json';
const OWN = 'crates/game/assets/own.ron';
const manifest = (name) => `[package]\nname = "${name}"\nversion = "0.1.0"\n`;

try {
  const repo = identify(adopted(false));
  const put = (rel, text) => {
    mkdirSync(dirname(join(repo, rel)), { recursive: true });
    writeFileSync(join(repo, rel), text);
  };
  put('crates/content/Cargo.toml', manifest('demo-content'));
  put('crates/content/src/materials.rs', 'fn load() -> &\'static str {\n    include_str!(\n        "../../game/assets/tuning/finishes.json"\n    )\n}\n// include_str!("../../game/assets/tuning/plain.json")\n');
  put('crates/game/Cargo.toml', manifest('demo-game'));
  put('crates/game/src/cache.rs', 'const OWN: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/own.ron"));\ninclude!("part.rs");\n');
  put('crates/game/src/part.rs', 'fn part() {}\n');
  put('crates/content/tests/icon.rs', 'const ICON: &[u8] = include_bytes!("../../game/assets/icon.svg");\n');
  put('crates/game/assets/icon.svg', '<svg/>\n');
  put('crates/content/src/lib.rs', '#![doc = include_str!("../README.md")]\n#![doc = include_str!("../GUIDE.md")]\n');
  put('crates/content/README.md', 'Prose.\n```text\nnot code\n```\n');
  put('crates/content/GUIDE.md', '```\nassert!(true);\n```\n');
  put(FINISHES, '{}\n');
  put(PLAIN, '{}\n');
  put(OWN, '()\n');
  git(['add', '.'], repo);
  git(['commit', '-q', '-m', 'seed'], repo);

  const judge = (changed, { message = '', isExcluded } = {}) => crateCoverageViolation({ root: repo, changed, mode: 'tree', git: run, message, isExcluded });

  const embedded = judge([FINISHES]) ?? '';
  ok('an embedded data file maps to the embedding crate, across a multi-line macro', /finishes\.json {2}is embedded by crates\/content\/src\/materials\.rs \(crate demo-content\)/.test(embedded));
  ok('the refusal names a targeted test and the tag', embedded.includes('cargo test -p demo-content --lib -- materials') && embedded.includes('[tested: demo-content]'));
  ok('a plain asset, named only in a comment, does not', judge([PLAIN]) === null);
  ok('include_bytes! from a test file counts, naming that test', (judge(['crates/game/assets/icon.svg']) ?? '').includes('cargo test -p demo-content --test icon'));
  ok('a documentation embed with no doctest does not', judge(['crates/content/README.md']) === null);
  ok('a documentation embed with a doctest names the doc run', (judge(['crates/content/GUIDE.md']) ?? '').includes('cargo test -p demo-content --doc'));
  ok('a concat! of the manifest directory resolves', /own\.ron.*demo-game/.test(judge([OWN]) ?? ''));
  ok('an include! of a source file inside its own crate is not reported', judge(['crates/game/src/part.rs']) === null);
  ok('[tested: crate] naming every embedding crate passes', judge([FINISHES, OWN], { message: 'x [tested: demo-content, demo-game]' }) === null);
  ok('[tested:] naming another crate does not', /demo-content/.test(judge([FINISHES], { message: 'x [tested: demo-game]' }) ?? ''));
  ok('[no-test: reason] lifts it', judge([FINISHES], { message: 'x [no-test: whitespace]' }) === null);
  ok('the crate-test-coverage exclusion lifts it', judge([FINISHES], { isExcluded: (f) => f === FINISHES }) === null);

  put('crates/content/tests/finishes.rs', '#[test]\nfn t() {}\n');
  put('crates/content/test-map.json', JSON.stringify({ covers: { 'src/materials.rs': ['tests/finishes.rs'] } }));
  ok('a crate map names the covering test', (judge([FINISHES]) ?? '').includes('cargo test -p demo-content --test finishes'));
  ok('a crate root has no module filter to name', targetedTest('c', 'src/lib.rs').endsWith('--lib -- <test name>'));

  put(FINISHES, '{"a": 1}\n');
  git(['add', FINISHES], repo);
  const gate = (message) => hook('commit-gate.mjs', { tool_name: 'Bash', tool_input: { command: `git commit -m "${message}"` } }, repo);
  const refused = gate('add a finish');
  ok('the commit gate refuses the data commit, naming the crate', refused.code === 2 && /crate-test-coverage/.test(refused.out) && /demo-content/.test(refused.out));
  ok('the commit gate lets [tested: crate] through this check', !/crate-test-coverage|embeds/.test(gate('add a finish [tested: demo-content]').out));
} finally {
  cleanup();
}
done();
