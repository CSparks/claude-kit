// A check that throws is told to the agent and filed, directly and through the launcher; an event with no channel to the
// agent (a stop) keeps the notice for the next prompt (KIT-T2218). Run: node hooks/check-fault.test.mjs

import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { adopted, cleanup, ENV, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('check-fault');
const KIT = fileURLToPath(new URL('../..', import.meta.url));
const FAULT = /KIT FAULT \(store-shell-gate\).*threw and was SKIPPED.*ReferenceError: BROKEN_STORE_SHELL/;

try {
  // A copy of the kit in which one gate's library throws.
  const broken = tmpDir('check-fault-kit-');
  for (const dir of ['hooks', 'scripts']) cpSync(join(KIT, dir), join(broken, dir), { recursive: true });
  writeFileSync(join(broken, 'hooks', 'legacy', 'lib', 'store-shell-write.mjs'),
    'export const shellStoreWrites = () => { throw new ReferenceError("BROKEN_STORE_SHELL"); };\n');

  const store = tmpDir('check-fault-store-');
  mkdirSync(join(store, '.ai', 'tickets'), { recursive: true });
  writeFileSync(join(store, '.ai', 'config.yml'), 'key: FT\n');
  const target = adopted(false);

  const run = (args, event, session) => {
    const ran = spawnSync(process.execPath, args.map((a, i) => (i ? a : join(broken, 'hooks', 'legacy', a))), {
      cwd: target, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_BUG_STORE: store },
      input: JSON.stringify({ hook_event_name: event, session_id: session, tool_name: 'Bash', tool_input: { command: 'echo x' }, prompt: 'go on' }),
    });
    return { status: ran.status, out: ran.stdout || '', err: ran.stderr || '' };
  };
  const context = (out) => { try { return JSON.parse(out).hookSpecificOutput.additionalContext || ''; } catch { return out; } };
  const tickets = () => readdirSync(join(store, '.ai', 'tickets')).length;

  const direct = run(['store-shell-gate.mjs'], 'PreToolUse', 'S1');
  ok('the call is not stopped', direct.status === 0);
  ok('the agent is told directly', FAULT.test(context(direct.out)));
  ok('one ticket is filed', tickets() === 1);

  const launched = run(['compat-run.mjs', 'store-shell-gate.mjs'], 'PreToolUse', 'S1');
  ok('the agent is told through the launcher', launched.status === 0 && FAULT.test(context(launched.out)));
  ok('a repeat files no new ticket', tickets() === 1);

  const stopped = run(['store-shell-gate.mjs'], 'Stop', 'S2');
  ok('a stop is not blocked and carries no context', stopped.status === 0 && !stopped.out.includes('additionalContext'));
  const next = run(['compat-run.mjs', 'capture-prompt.mjs'], 'UserPromptSubmit', 'S2');
  ok('the next prompt carries the notice of the stop', FAULT.test(next.out));
  const after = run(['compat-run.mjs', 'capture-prompt.mjs'], 'UserPromptSubmit', 'S2');
  ok('the notice is carried once', !FAULT.test(after.out));
} finally {
  cleanup();
  done();
}
