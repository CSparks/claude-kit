// A commit-gate check that throws is skipped, never silently (KIT-T2217): the call is allowed, the agent is told the
// check and the error, one kit ticket is filed, and the other checks still refuse. Run: node hooks/commit-gate-fault.test.mjs

import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { adopted, cleanup, ENV, git, identify, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('commit-gate-fault');
const KIT = fileURLToPath(new URL('../..', import.meta.url));

try {
  // A copy of the gate whose claim library throws, as a missing import did.
  const broken = tmpDir('commit-fault-kit-');
  for (const dir of ['hooks', 'scripts']) cpSync(join(KIT, dir), join(broken, dir), { recursive: true });
  writeFileSync(join(broken, 'hooks', 'legacy', 'lib', 'commit-agent-claims.mjs'), [
    'const broken = () => { throw new ReferenceError("STAGED_PATCH_ROUTE is not defined"); };',
    'export const claimSubmodulePin = () => {};',
    'export const foreignClaims = broken;',
    'export const unclaimedStaged = broken;',
    'export const foreignClaimMessage = broken;',
    'export const unclaimedStagedMessage = broken;',
    '',
  ].join('\n'));

  const store = tmpDir('commit-fault-store-');
  mkdirSync(join(store, '.ai', 'tickets'), { recursive: true });
  writeFileSync(join(store, '.ai', 'config.yml'), 'key: FT\n');
  const target = identify(adopted(false));
  writeFileSync(join(target, 'notes.md'), 'x\n');
  git(['add', '--', 'notes.md'], target);
  writeFileSync(join(target, 'code.rs'), 'pub fn f() {}\n');

  const run = (command) => spawnSync(process.execPath, [join(broken, 'hooks', 'legacy', 'commit-gate.mjs')], {
    cwd: target, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_BUG_STORE: store },
    input: JSON.stringify({ hook_event_name: 'PreToolUse', session_id: 'S1', tool_input: { command } }),
  });
  const tickets = () => readdirSync(join(store, '.ai', 'tickets')).map((n) => readFileSync(join(store, '.ai', 'tickets', n), 'utf8'));

  const allowed = run('git commit -m "implements KIT-T2217"');
  ok('a commit is not stopped by a broken check', allowed.status === 0);
  const context = allowed.stdout ? JSON.parse(allowed.stdout).hookSpecificOutput.additionalContext : '';
  ok('the agent is told the check and the error', /other-writer-claim check threw and was SKIPPED.*ReferenceError: STAGED_PATCH_ROUTE is not defined/.test(context));
  ok('every broken check is named', /unclaimed-staged check threw/.test(context));
  ok('one kit ticket per check is filed, with the error', tickets().length === 2 && tickets().every((t) => /gate-check-error:commit-gate:/.test(t) && /STAGED_PATCH_ROUTE/.test(t)));
  run('git commit -m "implements KIT-T2217"');
  ok('a repeat files no new ticket', tickets().length === 2);

  git(['add', '--', 'code.rs'], target);
  const blocked = run('git commit -m "no citation"');
  ok('the other checks still refuse, and the fault is shown with the refusal', blocked.status === 2 && /code commit|changes code/.test(blocked.stderr) && /KIT FAULT \(commit-gate\)/.test(blocked.stderr));
} finally {
  cleanup();
  done();
}
