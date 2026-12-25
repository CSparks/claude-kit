// shell-checks-parity-refused (KIT-T2257): the calls a check refuses, each judged the same through the shared process as by checks in
// processes of their own (shell-checks-parity.test.mjs holds the calls that pass).
// Run: node hooks/shell-checks-parity-refused.test.mjs

import { cleanup, reporter } from '../test-harness.mjs';
import { compareCalls } from './shell-checks-harness.mjs';

const { ok, done } = reporter('shell-checks-parity-refused');

try {
  await compareCalls({
    'a second branch': { command: 'git switch -c feature', refusedBy: 'branch-guard.mjs' },
    'a commit with no ticket': { command: 'git commit -m "wip"', refusedBy: 'commit-gate.mjs' },
    'a tree search': { command: 'grep -rn foo src', refusedBy: 'query-gate.mjs' },
    'a shell write of source': { command: 'sed -i s/a/b/ src/a.ts', refusedBy: 'source-shell-gate.mjs' },
    'a shell write of the store': { command: 'rm .ai/tickets/KIT-T001-x.md', refusedBy: 'store-shell-gate.mjs' },
    'two refusals at once': { command: 'git switch -c other && sed -i s/a/b/ src/a.ts', refusedBy: 'branch-guard.mjs' },
    'a python that would hang': { command: 'python -', refusedBy: 'python-stdin-gate.mjs' },
    'a write of the machine registry': { command: 'echo {} > ~/.claude/claude-kit-projects.json', refusedBy: 'registry-guard.mjs' },
    'a cargo build with no writer': { command: 'cargo check -p x', refusedBy: 'build-wrap.mjs' },
    'a subagent build in the background': { command: 'cargo check', background: true, agent: true, refusedBy: 'broker-wait-gate.mjs' },
    'a subagent running a hook': { command: 'node hooks/commit-gate.mjs < p.json', agent: true, refusedBy: 'claims-release-gate.mjs' },
    'a followed broker log': { command: 'tail -F target/broker/logs/daemon-1.log', refusedBy: 'broker-log-gate.mjs' },
    'a quote left open': { command: 'git checkout -b "x', refusedBy: 'branch-guard.mjs' },
  }, ok);
} finally {
  cleanup();
}
done();
