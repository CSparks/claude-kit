#!/usr/bin/env node
// crate-coverage.test.mjs — a commit that adds public Rust functionality to a crate with a test map needs a covering test
// in that map (KIT-T2025, part 2). Run: node hooks/crate-coverage.test.mjs

import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { git as run } from '../lib.mjs';
import { crateCoverageViolation } from './lib/crate-coverage.mjs';
import { adopted, cleanup, git, hook, identify, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('crate-coverage');
const CRATE = 'crates/x';
const FOO = `pub fn a() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n`;
const MAP = (covers = {}, extra = {}) => `${JSON.stringify({ covers, extra }, null, 2)}\n`;

try {
  const repo = identify(adopted(false));
  const put = (rel, text) => {
    mkdirSync(dirname(join(repo, rel)), { recursive: true });
    writeFileSync(join(repo, rel), text);
  };
  const crate = (rel) => `${CRATE}/${rel}`;
  put(crate('Cargo.toml'), '[package]\nname = "x"\nversion = "0.1.0"\n');
  put(crate('src/lib.rs'), 'pub mod foo;\nmod hidden;\n');
  put(crate('src/foo.rs'), FOO);
  put(crate('src/hidden.rs'), 'pub fn h() {}\n');
  put(crate('test-map.json'), MAP({ 'src/foo.rs': ['src/foo.rs'] }));
  put('loose/Cargo.toml', '[package]\nname = "loose"\nversion = "0.1.0"\n');
  put('loose/src/lib.rs', 'pub fn l() {}\n');
  git(['add', '.'], repo);
  git(['commit', '-q', '-m', 'seed'], repo);

  const judge = (changed, { message = '', isExcluded } = {}) => crateCoverageViolation({ root: repo, changed, mode: 'tree', git: run, message, isExcluded });
  const reset = () => { git(['checkout', '-q', '--', '.'], repo); git(['clean', '-qfd', '--', '.'], repo); };
  const declareBaz = () => put(crate('src/lib.rs'), 'pub mod foo;\npub mod baz;\nmod hidden;\n');

  put(crate('src/foo.rs'), FOO.replace('pub fn a() {}', 'pub fn a() {}\npub fn c(x: u8) -> u8 { x }'));
  ok('a new pub fn in a file the map covers passes', judge([crate('src/foo.rs')]) === null);
  reset();

  declareBaz();
  put(crate('src/baz.rs'), 'pub fn z() {}\n');
  const bare = judge([crate('src/lib.rs'), crate('src/baz.rs')]);
  ok('a new file with a pub fn and no map entry is refused', /baz\.rs.*no map entry/.test(bare ?? ''));
  ok('the refusal names the crate map regeneration', /crate-map\.mjs crates\/x/.test(bare ?? ''));
  ok('[no-test: reason] in the message lifts it', judge([crate('src/baz.rs')], { message: 'add baz [no-test: generated bindings]' }) === null);
  ok('the crate-test-coverage exclusion lifts it', judge([crate('src/baz.rs')], { isExcluded: (f) => f.endsWith('baz.rs') }) === null);

  put(crate('src/baz_tests.rs'), 'pub fn helper() {}\n#[test]\nfn t() {}\n');
  put(crate('test-map.json'), MAP({ 'src/foo.rs': ['src/foo.rs'], 'src/baz.rs': ['src/baz_tests.rs'] }));
  ok('a map entry naming an existing test passes', judge([crate('src/baz.rs'), crate('src/baz_tests.rs'), crate('test-map.json')]) === null);
  put(crate('test-map.json'), MAP({ 'src/foo.rs': ['src/foo.rs'], 'src/baz.rs': ['src/gone_tests.rs'] }));
  ok('a map entry naming a test that does not exist is refused', /baz\.rs.*no longer exist/.test(judge([crate('src/baz.rs')]) ?? ''));
  put(crate('test-map.json'), MAP({ 'src/foo.rs': ['src/foo.rs'] }, { 'src/baz.rs': ['src/baz_tests.rs'] }));
  ok('the hand-kept extra section counts', judge([crate('src/baz.rs')]) === null);
  ok('a test file is not judged, whatever it declares', judge([crate('src/baz_tests.rs')]) === null);
  reset();

  declareBaz();
  put(crate('src/baz.rs'), 'impl Default for Z { fn default() -> Self { Z } }\n');
  ok('a new impl header counts as functionality', /baz\.rs/.test(judge([crate('src/baz.rs')]) ?? ''));
  put(crate('src/baz.rs'), 'pub struct Z;\n');
  ok('a new pub struct counts', /baz\.rs/.test(judge([crate('src/baz.rs')]) ?? ''));
  put(crate('src/baz.rs'), 'pub trait T {}\n');
  ok('a new pub trait counts', /baz\.rs/.test(judge([crate('src/baz.rs')]) ?? ''));
  put(crate('src/baz.rs'), 'fn private() {}\npub const N: u8 = 1;\n// pub fn commented() {}\n');
  ok('a private fn, a pub const and a comment are no functionality', judge([crate('src/baz.rs')]) === null);
  put(crate('src/baz.rs'), '#[cfg(test)]\nmod tests {\n    pub fn helper() {}\n}\n');
  ok('a pub fn inside the test module is no functionality', judge([crate('src/baz.rs')]) === null);
  reset();

  put(crate('src/foo.rs'), '#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n');
  ok('removing a pub fn is no new functionality', judge([crate('src/foo.rs')]) === null);
  reset();

  put(crate('src/hidden.rs'), 'pub fn h() {}\npub fn more() {}\n');
  ok('a file of a private module is not judged', judge([crate('src/hidden.rs')]) === null);
  reset();

  put('loose/src/lib.rs', 'pub fn l() {}\npub fn m() {}\n');
  ok('a crate with no map is not judged', judge(['loose/src/lib.rs']) === null);
  reset();

  mkdirSync(join(repo, '.ai'), { recursive: true });
  declareBaz();
  put(crate('src/baz.rs'), 'pub fn z() {}\n');
  git(['add', '-A'], repo);
  const gate = (message) => hook('commit-gate.mjs', { tool_name: 'Bash', tool_input: { command: `git commit -m "${message}"` } }, repo);
  const refused = gate('add baz');
  ok('the commit gate refuses it, naming the check', refused.code === 2 && /crate-test-coverage/.test(refused.out) && /baz\.rs/.test(refused.out));
  ok('the commit gate lets [no-test: reason] through this check', !/crate-test-coverage|no covering test/.test(gate('add baz [no-test: bindings only]').out));
  rmSync(join(repo, crate('src/baz.rs')), { force: true });
} finally {
  cleanup();
}
done();
