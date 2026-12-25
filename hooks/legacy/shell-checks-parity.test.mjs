// shell-checks-parity (KIT-T2257): every check of a shell call answers the same through the shared process as in a process of its
// own: the same status, the same texts, the same state files. Here the calls no check refuses, with the events after them.
// Run: node hooks/shell-checks-parity.test.mjs

import { cleanup, reporter } from '../test-harness.mjs';
import { compareCalls } from './shell-checks-harness.mjs';

const { ok, done } = reporter('shell-checks-parity');

try {
  await compareCalls({
    'a plain command': { command: 'echo hello' },
    'a command of PowerShell': { tool: 'PowerShell', command: 'Get-ChildItem | Select-Object -First 3' },
    'a commit that names a ticket': { command: 'git commit -m "x (implements KIT-T001)"' },
    'a labelled background call': { command: 'npm run dev', background: true },
    'a release of claims': { command: 'node scripts/claims.mjs --release abc' },
    'a pull': { command: 'git pull' },
    'a redirect into a log': { command: 'node x.mjs > out.log 2>&1' },
  }, ok);
} finally {
  cleanup();
}
done();
