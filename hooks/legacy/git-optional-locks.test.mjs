// A hook or kit script that only reads a checkout takes no index lock (KIT-T2232): `git status` refreshes the index under
// .git/index.lock by default, and a process ended at its time limit while it holds that lock leaves it behind.
// Run: node hooks/git-optional-locks.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync, utimesSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { cleanup, reporter } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';
import { git, gitTry } from '../lib/exec.mjs';

const { ok, done } = reporter('git-optional-locks');

const LAUNCHER = fileURLToPath(new URL('./compat-run.mjs', import.meta.url));
const REL = 'src/a.mjs';

try {
  const h = handWriteHarness();
  delete process.env.GIT_OPTIONAL_LOCKS;
  const env = { ...process.env, CLAUDE_KIT_TURN_STATE: h.state };
  // A checkout whose index holds a stale time for a tracked file: a refreshing read rewrites the index.
  const staleRepo = () => {
    const d = h.fresh();
    const past = new Date('2020-01-01T00:00:00Z');
    utimesSync(join(d, REL), past, past);
    return d;
  };
  const index = (d) => readFileSync(join(d, '.git', 'index'));
  const leavesIndex = (read) => {
    const d = staleRepo();
    const before = index(d);
    read(d);
    return before.equals(index(d));
  };

  ok('control: a plain git status rewrites the stale index', !leavesIndex((d) => execFileSync('git', ['-C', d, 'status', '--porcelain'])));
  ok('the shared git helper reads without refreshing the index', leavesIndex((d) => git(['status', '--porcelain'], d)));
  ok('so does the form that reports failure', leavesIndex((d) => gitTry(['status', '--porcelain'], d)));
  ok('a launched hook reads without refreshing the index', leavesIndex((d) => spawnSync(process.execPath, [LAUNCHER, '--live', 'hand-write-detect.mjs'], {
    cwd: d, env, encoding: 'utf8',
    input: JSON.stringify({ hook_event_name: 'PreToolUse', session_id: 'S', tool_use_id: 'c1', tool_name: 'Bash', cwd: d, tool_input: { command: 'node scratch.js' } }),
  })));
} finally {
  cleanup();
}

done();
