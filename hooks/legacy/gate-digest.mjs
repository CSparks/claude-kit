#!/usr/bin/env node
// SessionStart (matcher: compact) — after a context compaction the session keeps the dispatch tags it used before
// (job, model, maintainer-words) but not the per-type ones ([paths:], [conformance:]), and nothing re-triggers "read
// q gates agent before the first gated call". This prints the gate digest (gate-protocol.mjs gateDigest) on a compact
// start only; a startup, resume or clear prints nothing. The standing rules come in their own message (rules-start.mjs,
// KIT-D201); a registration that passes no --rules-apart still gets them closing the digest. Not a gate: always exit 0, fail-open.

import { payload, gitRoot } from '../lib.mjs';
import { gateDigest } from '../lib/gate-protocol.mjs';
import { lessonsDigest } from './lib/lessons-digest.mjs';
import { ruleBlockLines, rulesApart } from '../lib/rule-block.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const COMPACT_SOURCE = 'compact';

try {
  const p = await payload();
  if (p && p.source === COMPACT_SOURCE) console.log([...gateDigest(), ...lessonsDigest(gitRoot()), ...(rulesApart() ? [] : ruleBlockLines())].join('\n'));
} catch (e) {
  checkFault('gate-digest', 'digest', e);
}
process.exit(0);
