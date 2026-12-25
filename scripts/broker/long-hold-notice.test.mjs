// long-hold-notice.test.mjs — a build holding its folder past 5 minutes while others wait is written once for its
// session's coordinator, naming the waiters (KIT-T2339). Controls: a young hold, and a hold in its test run, write nothing.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { acquireBuildSlot } from './build-slot.mjs';
import { LONG_HOLD_MS } from './build-grant.mjs';
import { NOTICE_DIR } from './long-hold-notice.mjs';
import { WIDTH_ENV } from './build-width.mjs';

const PROBES = { physicalCores: () => 10, commitFreeBytes: () => Infinity, gameRunning: () => false };

function waitBehind({ heldForMs, phase }, then) {
  const dir = mkdtempSync(join(tmpdir(), 'long-hold-'));
  const saved = [process.env.CLAUDE_KIT_BUILD_SLOT_DIR, process.env[WIDTH_ENV]];
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = dir;
  delete process.env[WIDTH_ENV];
  const rec = (extra) => JSON.stringify({ pid: process.pid, host: hostname(), cwd: '.', jobs: 2, targetDir: '/t/a', ...extra });
  try {
    writeFileSync(join(dir, 'slot-001'), rec({ label: 'cargo test --test measure', writer: 'sess-1|holder', phase, ts: new Date(Date.now() - heldForMs).toISOString() }));
    mkdirSync(join(dir, 'queue'), { recursive: true });
    writeFileSync(join(dir, 'queue', '000000000000001-other'), rec({ label: 'cargo test -p y', writer: 'sess-1|second', elastic: true, ts: new Date().toISOString() }));
    let polls = 0;
    acquireBuildSlot('cargo check -p x', { jobs: 2, elastic: true, probes: PROBES, pollMs: 10, label: 'cargo check -p x', shouldCancel: () => ++polls > 2, meta: { targetDir: '/t/a', writer: 'sess-1|first', kind: 'check' } }).release();
    const notices = join(dir, NOTICE_DIR);
    then(existsSync(notices) ? readdirSync(notices).map((name) => ({ name, text: readFileSync(join(notices, name), 'utf8') })) : []);
  } finally {
    ['CLAUDE_KIT_BUILD_SLOT_DIR', WIDTH_ENV].forEach((k, i) => { if (saved[i] === undefined) delete process.env[k]; else process.env[k] = saved[i]; });
    rmSync(dir, { recursive: true, force: true });
  }
}

test('a hold past 5 minutes that others wait for is written once, for its session, naming holder and waiters', () => {
  waitBehind({ heldForMs: LONG_HOLD_MS + 1000 }, (notices) => {
    assert.deepEqual(notices.map((n) => n.name), ['sess-1--slot-001.notice']);
    const [{ text }] = notices;
    for (const part of ['holder', 'cargo test --test measure', 'first', 'cargo check -p x', 'second', 'cargo test -p y', 'Nothing was stopped']) assert.ok(text.includes(part), `${part}: ${text}`);
  });
});

test('control: a hold under 5 minutes writes nothing', () => {
  waitBehind({ heldForMs: LONG_HOLD_MS - 60000 }, (notices) => assert.deepEqual(notices, []));
});

test('control: a long hold in its test run holds no folder and writes nothing', () => {
  waitBehind({ heldForMs: LONG_HOLD_MS + 1000, phase: 'running' }, (notices) => assert.deepEqual(notices, []));
});
