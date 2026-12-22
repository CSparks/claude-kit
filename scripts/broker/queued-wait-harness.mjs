// queued-wait-harness — test support for detached runs that wait for cores (KIT-T2173). A run's build joins the queue only
// after its shell and runner have started, which takes as long as the machine's load makes it: a test times a hold or reads
// the recorded wait from the moment the build says it waits, never from the start of the run.
//
//   await buildQueued(record, limitS)   returns once the run's build waits; fails after `limitS` seconds

import assert from 'node:assert/strict';
import { waitingDirOf } from './detached-run.mjs';
import { readWaiting } from './run-waiting.mjs';

const CHECK_MS = 50;

export async function buildQueued(record, limitS) {
  const until = Date.now() + limitS * 1000;
  while (!readWaiting(waitingDirOf(record)).waiting) {
    assert.ok(Date.now() < until, 'the build never joined the queue');
    await new Promise((resolve) => setTimeout(resolve, CHECK_MS));
  }
}
