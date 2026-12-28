// A compile that keeps its cores busy grows into free ones, leaving those a newcomer starts on.
import '../../hooks/lib/under-test.mjs';
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { phaseWatch, widthWhileRunning } from './build-phase.mjs';
import { openJobPool } from './job-pool.mjs';

const BUILT = fileURLToPath(new URL('../../rust/target/debug/kit-build.exe', import.meta.url));
const POLL = 5000;

describe('a build that turns out larger than expected', () => {
  test('widthWhileRunning grows only a busy build with no waiter, and leaves a newcomer its cores', () => {
    const width = (over) => widthWhileRunning({ width: 4, ceiling: 14, busy: 4, waiting: () => false, room: () => 10, ...over });
    assert.deepEqual([width({ busy: 2 }), width({ waiting: () => true }), width({}), width({ room: () => 4 }), width({ room: () => 40 })], [4, 4, 10, 4, 14]);
  });

  test('phaseWatch charges the wider grant, grows the pool and never narrows it', () => {
    const records = [];
    const grown = [];
    let at = 0;
    let waiting = false;
    const rows = [{ pid: 1, ppid: 0, name: 'cargo.exe', cpuMs: 0 }, ...[2, 3, 4, 5].map((pid) => ({ pid, ppid: 1, name: 'rustc.exe', cpuMs: 0 }))];
    const watch = phaseWatch({ slot: { granted: 4, update: (p) => records.push(p) }, pid: 1, list: () => rows, now: () => at, pollMs: POLL, shrinkCompile: true, room: () => 10, stretch: { ceiling: 14, waiting: () => waiting, grow: (n) => grown.push(n) } });
    watch.poll();
    waiting = true;
    at += POLL;
    watch.poll();
    assert.deepEqual(grown, [10]);
    assert.deepEqual(records.map((r) => [r.full, r.jobs]), [[10, 10], [10, 10]]);
  });

  test('the pool program names a jobserver for cargo', { skip: process.platform !== 'win32' || !existsSync(BUILT) }, async () => {
    const pool = await openJobPool({ cores: 2, ceiling: 8, program: BUILT });
    assert.match(pool.env.CARGO_MAKEFLAGS, /--jobserver-auth=claude_kit_jobs_/);
    pool.grow(8);
    pool.close();
    assert.equal(await openJobPool({ cores: 8, ceiling: 8, program: BUILT }), null);
  });
});
