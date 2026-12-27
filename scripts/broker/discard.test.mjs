// discard.test.mjs — builds that poll one queue folder while records of ended processes keep appearing in it all live on.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { discard } from './discard.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';

const POLLERS = 6;
const POLL_MS = 2500;
const RECORDS_A_TICK = 4;
const TICK_MS = 5;
const DEAD_PID = 999999;
const STORE = new URL('./build-slot-store.mjs', import.meta.url).href;
const POLL = `
const { liveTicketRecords, liveHolds, queueDir } = await import(${JSON.stringify(STORE)});
const until = Date.now() + ${POLL_MS};
while (Date.now() < until) { liveTicketRecords(queueDir()); liveHolds(); }
`;

test('a file that is not there is gone', () => {
  assert.equal(discard(join(tmpdir(), `no-such-record-${process.pid}`)), true);
});

test('waiting builds that delete the same dead tickets and holds at once do not end', async () => {
  const slots = mkdtempSync(join(tmpdir(), 'slot-race-'));
  mkdirSync(join(slots, 'queue'));
  const pollers = Array.from({ length: POLLERS }, () => new Promise((done) => {
    const child = spawn(process.execPath, ['--input-type=module', '-e', POLL], { env: { ...process.env, CLAUDE_KIT_BUILD_SLOT_DIR: slots }, stdio: ['ignore', 'ignore', 'pipe'] });
    let text = '';
    child.stderr.on('data', (chunk) => { text += chunk; });
    child.on('exit', (code) => done(code === 0 ? '' : text));
  }));
  const dead = JSON.stringify({ pid: DEAD_PID, host: hostname(), jobs: 1, ts: new Date().toISOString() });
  let made = 0;
  const making = setInterval(() => {
    for (let i = 0; i < RECORDS_A_TICK; i += 1) {
      made += 1;
      writeFileSync(join(slots, 'queue', `${made}-x`), dead);
      writeFileSync(join(slots, `${SLOT_PREFIX}${made}`), dead);
    }
  }, TICK_MS);
  try {
    assert.deepEqual((await Promise.all(pollers)).filter(Boolean), []);
  } finally {
    clearInterval(making);
    rmSync(slots, { recursive: true, force: true, maxRetries: 5 });
  }
});
