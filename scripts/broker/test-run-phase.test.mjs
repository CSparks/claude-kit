// test-run-phase.test.mjs — a held `cargo test` ends its write hold at cargo's first `Running <binary>` line and takes it back at
// `Doc-tests` (KIT-T1673); while it compiles, a write into its scope stays refused. Run: node --test scripts/broker/test-run-phase.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { testOutputPhase, watchTestOutput } from './test-run-phase.mjs';
import { compilingHolds } from '../../hooks/lib/build-write-hold.mjs';

const crate = mkdtempSync(join(tmpdir(), 'trp-crate-'));
mkdirSync(join(crate, 'src'), { recursive: true });
writeFileSync(join(crate, 'Cargo.toml'), '[package]\nname = "x"\nversion = "0.1.0"\nedition = "2021"\n');
writeFileSync(join(crate, 'src', 'lib.rs'), 'pub fn f() {}\n');
const LIB = join(crate, 'src', 'lib.rs');

// A held build fed cargo's stderr chunk by chunk: the phase it ends in after each chunk, and what it forwarded.
function heldTest() {
  const stream = new EventEmitter();
  const hold = { scope: [crate], writer: 'S1|builder', phase: 'compiling' };
  const forwarded = [];
  watchTestOutput(stream, {
    write: (chunk) => forwarded.push(String(chunk)),
    onRunning: () => { hold.phase = 'running'; },
    onCompiling: () => { hold.phase = 'compiling'; },
  });
  const feed = (text) => stream.emit('data', Buffer.from(text));
  const held = () => compilingHolds({ file: LIB, holds: [hold] }).length > 0;
  return { feed, held, hold, forwarded };
}

test('while cargo still compiles, a write into the scope stays held; at the first Running line it is released', () => {
  const t = heldTest();
  t.feed('   Compiling x v0.1.0 (D:\\w\\x)\n');
  assert.equal(t.held(), true, 'compiling holds the sources');
  t.feed('    Finished `test` profile [unoptimized + debuginfo] target(s) in 41.2s\n');
  assert.equal(t.held(), true, 'Finished alone does not release: no binary is up yet');
  t.feed('     Running tests\\street_census.rs (target\\debug\\deps\\street_census-0f1e2d.exe)\n');
  assert.equal(t.held(), false, 'a running test binary reads no sources');
  t.feed('running 1 test\ntest census_town_seed ... ok\n');
  assert.equal(t.held(), false);
});

test('Doc-tests compiles from the sources again, so the hold comes back', () => {
  const t = heldTest();
  t.feed('     Running unittests src\\lib.rs (target\\debug\\deps\\x-1a2b.exe)\n');
  assert.equal(t.held(), false);
  t.feed('   Doc-tests x\n');
  assert.equal(t.held(), true);
});

test('a line split across chunks and colored output are read whole; every chunk is forwarded unchanged', () => {
  const t = heldTest();
  t.feed('\x1b[1m\x1b[92m     Running\x1b[0m unittests src\\lib.rs (target');
  assert.equal(t.held(), true, 'half a line decides nothing');
  t.feed('\\debug\\deps\\x-1a2b.exe)\n');
  assert.equal(t.held(), false);
  assert.equal(t.forwarded.join(''), '\x1b[1m\x1b[92m     Running\x1b[0m unittests src\\lib.rs (target\\debug\\deps\\x-1a2b.exe)\n');
});

test('control: a verbose compile step (Running `rustc ...`) and a cargo run program start are not a test binary', () => {
  assert.equal(testOutputPhase('     Running `rustc --crate-name x --edition=2021 src\\lib.rs`'), '');
  assert.equal(testOutputPhase('     Running `target\\debug\\game.exe`'), '');
  assert.equal(testOutputPhase('   Compiling x v0.1.0'), '');
  const t = heldTest();
  t.feed('     Running `rustc --crate-name x src\\lib.rs`\n');
  assert.equal(t.held(), true);
});
