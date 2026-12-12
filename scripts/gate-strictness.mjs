#!/usr/bin/env node
// gate-strictness — the CLI of the gate-strictness record (KIT-D190, lib/gate-strictness.mjs).
//   gate-strictness mark <check-id> <stopped|fair> ["<what it stopped>"]   verdict on a block: `stopped` = it stopped reasonable work
//   gate-strictness report                                                  checks that repeatedly stopped reasonable work (loosen candidates), then every check
// A verdict is never a loosening: the block is still satisfied as written, and loosening goes to the maintainer first.

import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { reportLines, recordVerdict, strictnessReport } from '../hooks/lib/gate-strictness.mjs';

const USAGE = 'usage: gate-strictness mark <check-id> <stopped|fair> ["<what it stopped>"] | gate-strictness report';
const VERDICTS = new Set(['stopped', 'fair']);

export function run(argv, out = console.log) {
  const [command, check, verdict, ...note] = argv;
  if (command === 'report') {
    reportLines(strictnessReport()).forEach((line) => out(line));
    return 0;
  }
  if (command === 'mark' && check && VERDICTS.has(verdict)) {
    recordVerdict({ check, stopped: verdict === 'stopped', note: note.join(' ') });
    out(`Recorded: ${check} ${verdict === 'stopped' ? 'stopped reasonable work' : 'was a fair block'}.`);
    return 0;
  }
  out(USAGE);
  return 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) process.exit(run(process.argv.slice(2)));
