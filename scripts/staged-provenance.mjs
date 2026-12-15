#!/usr/bin/env node
// Prints what the report-only provenance check of commit-gate would have refused in a repo (KIT-T1954).
//
//   node scripts/staged-provenance.mjs [repo]   counts by reason, then each distinct path and reason; repo defaults to cwd

import { gitRoot } from '../hooks/lib.mjs';
import { provenanceCounts } from '../hooks/lib/staged-provenance.mjs';

const root = gitRoot(process.argv[2] || process.cwd());
const { commits, reasons, refused } = provenanceCounts(root);
const lines = [
  `${root}: ${commits} commit call(s) judged, ${refused.length} file version(s) would be refused`,
  ...Object.entries(reasons).map(([reason, count]) => `  ${count}  ${reason}`),
  ...refused.map((r) => `  ${r.reason}  ${r.path}`),
];
process.stdout.write(`${lines.join('\n')}\n`);
