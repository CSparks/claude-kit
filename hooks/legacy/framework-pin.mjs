#!/usr/bin/env node
// SessionStart — report the framework pin of a consumer project (KIT-D141, KIT-T891 slice 1): pin, origin/main,
// the delta, may-break crates, a conflict forecast. It writes no tree; it wires an unwired submodule pre-push gate. Silent
// outside a consumer.
// CLAUDE_KIT_PIN_FETCH=0 skips the fetch. Fail-open: any error prints nothing and exits 0.

import { gitRoot } from '../lib/paths.mjs';
import { payload } from '../lib/stdin.mjs';
import { checkFault } from '../lib/check-fault.mjs';

try {
  const root = gitRoot();
  if (root) {
    const { frameworkPinReport } = await import('./lib/framework-pin.mjs');
    const report = await frameworkPinReport(root, { fetch: process.env.CLAUDE_KIT_PIN_FETCH !== '0' });
    if (report) process.stdout.write(`${report}\n`);
  }
} catch (e) {
  await payload();
  checkFault('framework-pin', 'pin-report', e);
}
process.exit(0);
