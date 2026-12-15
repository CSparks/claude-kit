// hand-write-detect ended at its time limit refuses instead of failing open (KIT-T1945): before a call the call does not
// run; after it, what changed since the call's snapshot is held from commit until it is re-saved. A command that cannot
// write, and every other hook, still pass. Run: node hooks/hand-write-timeout.test.mjs

import { cpSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';

import { ENV, HOOKS, cleanup, reporter, tmpDir } from './test-harness.mjs';
import { handWriteHarness } from './hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-timeout');

const LIMIT_MS = 1500;
const OUTER_MS = 30000;
const SCRIPT = 'hand-write-detect.mjs';
const A9 = 'export const a = 9;\n';

try {
  const { state, spawnHook, commit, fresh } = handWriteHarness();
  // A copy of the hooks in which the check, and one unrelated hook, never end. The kit bug filer is left out.
  const copy = tmpDir('hw-limit-');
  const keep = (src) => !/\.test\.mjs$|kit-bug\.mjs$/.test(src);
  cpSync(HOOKS, join(copy, 'hooks'), { recursive: true, filter: keep });
  cpSync(join(HOOKS, '..', 'scripts'), join(copy, 'scripts'), { recursive: true, filter: keep });
  writeFileSync(join(copy, 'hooks', SCRIPT), 'for (;;) {}\n');
  writeFileSync(join(copy, 'hooks', 'hang.mjs'), 'for (;;) {}\n');

  const env = { ...ENV, CLAUDE_KIT_LIVE: '1', CLAUDE_KIT_HOOK_LIMIT_MS: String(LIMIT_MS), CLAUDE_KIT_TURN_STATE: state };
  const launcher = join(copy, 'hooks', 'compat-run.mjs');
  const launch = (script, payload, cwd) => spawnSync(process.execPath, [launcher, script], {
    input: JSON.stringify(payload), cwd, encoding: 'utf8', env, timeout: OUTER_MS,
  });
  const input = (sid, command, event) => ({
    hook_event_name: event, session_id: sid, tool_use_id: 'slow', tool_name: 'Bash', tool_input: { command }, ...(event === 'PostToolUse' ? { tool_response: {} } : {}),
  });

  const d = fresh();
  const before = launch(SCRIPT, input('P1', 'node build.js', 'PreToolUse'), d);
  ok('ended before the call: the call is refused, and says it did not run', before.status === 2 && /did not run/.test(before.stderr), `${before.status} ${before.stderr}`);
  const listing = launch(SCRIPT, input('P2', 'ls -la', 'PreToolUse'), d);
  ok('a command that cannot write still runs', listing.status === 0, `${listing.status} ${listing.stderr}`);
  const unrelated = launch('hang.mjs', input('P3', 'node build.js', 'PreToolUse'), d);
  ok('CONTROL: any other hook ended at its limit still fails open', unrelated.status === 0 && /failing open/.test(unrelated.stderr), `${unrelated.status} ${unrelated.stderr}`);
  const bare = launch(SCRIPT, input('P4', 'node build.js', 'PreToolUse'), tmpDir('hw-bare-'));
  ok('a folder the check does not judge still runs', bare.status === 0, `${bare.status} ${bare.stderr}`);

  const silent = await new Promise((resolve) => {
    const child = spawn(process.execPath, [launcher, SCRIPT], { cwd: d, env });
    let stderr = '';
    child.stderr.on('data', (chunk) => { stderr += chunk; });
    const killer = setTimeout(() => child.kill(), OUTER_MS);
    child.on('close', (status) => { clearTimeout(killer); child.stdin.destroy(); resolve({ status, stderr }); });
  });
  ok('a call whose payload never arrived is refused too', silent.status === 2, `${silent.status} ${silent.stderr}`);

  const ended = (sid, command) => {
    const repo = fresh();
    spawnHook(SCRIPT, input(sid, command, 'PreToolUse'), repo);
    writeFileSync(join(repo, 'src', 'a.mjs'), A9);
    return { repo, r: launch(SCRIPT, input(sid, command, 'PostToolUse'), repo) };
  };
  const { repo, r } = ended('S1', 'node scratch.js');
  ok('ended before the comparison finished: it says the call was not checked', r.status === 2 && /could not be checked/.test(r.stderr), `${r.status} ${r.stderr}`);
  const refused = commit(repo, 'S1', ['src/a.mjs']);
  ok('the commit holding a file changed since the call began is refused and names it', refused.code === 2 && refused.out.includes('src/a.mjs') && /could not finish/.test(refused.out), refused.out);
  ok('a file unchanged since before the call commits', !commit(repo, 'S1', ['src/b.mjs']).out.includes('KIT-T706'));
  ok('another session is not held', !commit(repo, 'S9', ['src/a.mjs']).out.includes('KIT-T706'));
  const resave = spawnHook('pre-write.mjs', { session_id: 'S1', tool_input: { file_path: join(repo, 'src', 'a.mjs'), content: A9 } }, repo);
  ok('a re-save through Edit clears it: the commit passes', resave.status === 0 && !commit(repo, 'S1', ['src/a.mjs']).out.includes('KIT-T706'));
  const read = ended('S2', 'ls -la');
  ok('CONTROL: ended after a command that cannot write, nothing is held', read.r.status === 0 && !commit(read.repo, 'S2', ['src/a.mjs']).out.includes('KIT-T706'), read.r.stderr);
} finally {
  cleanup();
}
done();
