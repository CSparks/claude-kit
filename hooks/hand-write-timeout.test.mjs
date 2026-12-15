// hand-write-detect ended at its time limit refuses instead of failing open (KIT-T1945): before a call the call does not
// run; after it, what changed since the call's snapshot is held from commit until it is re-saved. A command that cannot
// write, and every other hook, still pass. Run: node hooks/hand-write-timeout.test.mjs

import { cpSync, readdirSync, writeFileSync } from 'node:fs';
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

  // KIT-T1948: the repo is the one the command acts in, as the hook itself finds it.
  const home = fresh();
  const away = fresh();
  const hop = `cd ${away.replace(/\\/g, '/')} && node scratch.js`;
  spawnHook(SCRIPT, input('C1', hop, 'PreToolUse'), home);
  writeFileSync(join(away, 'src', 'a.mjs'), A9);
  const hopped = launch(SCRIPT, input('C1', hop, 'PostToolUse'), home);
  ok('a command that starts in another repo is refused for that repo, not let through', hopped.status === 2, `${hopped.status} ${hopped.stderr}`);
  ok('and the other repo\'s commit is held', commit(away, 'C1', ['src/a.mjs']).out.includes('KIT-T706'));

  process.env.CLAUDE_KIT_TURN_STATE = state;
  const { snapshotSlot, pendingHandWrites } = await import('./lib/hand-writes.mjs');
  const { readTurnRecords, readTurnState, writeTurnState, stateDir } = await import('./lib/turn-state.mjs');
  const { gitRoot } = await import('./lib.mjs');
  const { isInertCommand } = await import('./lib/inert-command.mjs');

  ok('the launcher\'s ledger entry holds the verdict only, never the command',
    !JSON.stringify(readTurnRecords(gitRoot(repo), 'handwrites-S1')).includes('scratch.js') && readTurnRecords(gitRoot(repo), 'handwrites-S1').some((r) => r.op === 'unjudged'));

  // A snapshot left with no Post is an unjudged call once no call can still be running.
  const orphan = fresh();
  spawnHook(SCRIPT, input('O1', 'node scratch.js', 'PreToolUse'), orphan);
  writeFileSync(join(orphan, 'src', 'a.mjs'), A9);
  ok('a call that may still be running holds nothing', !commit(orphan, 'O1', ['src/a.mjs']).out.includes('KIT-T706'));
  const slot = snapshotSlot('O1', 'slow');
  const AGE_MS = 30 * 60000;
  writeTurnState(gitRoot(orphan), { ...readTurnState(gitRoot(orphan), slot), ts: Date.now() - AGE_MS }, slot);
  ok('a snapshot left behind with no Post holds what changed since it', commit(orphan, 'O1', ['src/a.mjs']).out.includes('KIT-T706'));
  ok('and a file unchanged since it commits', !commit(orphan, 'O1', ['src/b.mjs']).out.includes('KIT-T706'));
  ok('a re-save clears it', spawnHook('pre-write.mjs', { session_id: 'O1', tool_input: { file_path: join(orphan, 'src', 'a.mjs'), content: A9 } }, orphan).status === 0
    && !commit(orphan, 'O1', ['src/a.mjs']).out.includes('KIT-T706'));
  ok('a call that finished its check leaves nothing behind', (() => {
    const done = fresh();
    spawnHook(SCRIPT, input('O2', 'node scratch.js', 'PreToolUse'), done);
    spawnHook(SCRIPT, input('O2', 'node scratch.js', 'PostToolUse'), done);
    return readTurnState(gitRoot(done), snapshotSlot('O2', 'slow')) === null;
  })());

  // KIT-T1948: a command that cannot write takes no snapshot, so no scan stands in front of it.
  const reader = fresh();
  spawnHook(SCRIPT, input('R1', 'gate-strictness mark source-shell-write stopped "x"', 'PreToolUse'), reader);
  ok('a kit verb takes no snapshot', readTurnState(gitRoot(reader), snapshotSlot('R1', 'slow')) === null);
  spawnHook(SCRIPT, input('R2', 'node scratch.js', 'PreToolUse'), reader);
  ok('CONTROL: a call that can write does', readTurnState(gitRoot(reader), snapshotSlot('R2', 'slow')) !== null);
  const READERS = ['gate-strictness mark x stopped "y"', 'cap bug "x" --project claude-kit', 't notes KIT-T1 "x"', 'q code x', 'asked list', 'builds --status'];
  ok('the kit verbs and readers are inert', READERS.every((c) => isInertCommand(c, { root: gitRoot(reader) })), READERS.filter((c) => !isInertCommand(c, { root: gitRoot(reader) })).join('; '));
  ok('CONTROL: an unknown script is not', !isInertCommand('node scratch.js', { root: gitRoot(reader) }));

  // KIT-T1948: the turn state is private to the user.
  if (process.platform !== 'win32') {
    const fresh0 = join(tmpDir('hw-mode-'), 'state');
    process.env.CLAUDE_KIT_TURN_STATE = fresh0;
    writeTurnState(gitRoot(reader), { a: 1 }, 'mode');
    const { statSync } = await import('node:fs');
    ok('the state directory is 0700 and a state file 0600', (statSync(stateDir()).mode & 0o777) === 0o700 && (statSync(join(stateDir(), readdirSync(stateDir())[0])).mode & 0o777) === 0o600);
    process.env.CLAUDE_KIT_TURN_STATE = state;
  } else {
    console.log('  skip  state directory modes (Windows)');
  }
} finally {
  cleanup();
}
done();
