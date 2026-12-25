// hand-write-detect ended at its time limit refuses instead of failing open (KIT-T1945): before a call the call does not
// run; after it, what changed since the call's snapshot is held from commit until it is re-saved. A command that cannot
// write, and every other hook, still pass. Run: node hooks/hand-write-timeout.test.mjs

import { cpSync, readdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';

import { ENV, HOOKS, cleanup, reporter, tmpDir, hookFile } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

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
  writeFileSync(join(copy, 'hooks', 'legacy', SCRIPT), 'for (;;) {}\n');
  writeFileSync(join(copy, 'hooks', 'legacy', 'hang.mjs'), 'for (;;) {}\n');

  const env = { ...ENV, CLAUDE_KIT_LIVE: '1', CLAUDE_KIT_HOOK_LIMIT_MS: String(LIMIT_MS), CLAUDE_KIT_TURN_STATE: state };
  const launcher = join(copy, 'hooks', 'legacy', 'compat-run.mjs');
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
  // KIT-T2031: a line that provably reads only still runs when the check is ended at its limit; a line that may write does not.
  const READ_ONLY = [
    'git ls-files hooks | xargs sha256sum | head -3',
    'git ls-files hooks | xargs -n 1 -I{} sha256sum {} | head -3',
    'find D:/dev -maxdepth 2 -name rapid-game -type d | sort',
    'find . -name "*.rs" | xargs wc -l 2>&1',
  ];
  const MAY_WRITE = [
    'find . -name "*.tmp" -delete',
    'find . -name "*.rs" -exec sed -i s/a/b/ {} +',
    'git ls-files | xargs rm',
    'git ls-files | xargs sh -c "echo x"',
    'git ls-files | xargs sha256sum > src/sums.txt',
    'node scripts/mutate.mjs | head -3',
  ];
  READ_ONLY.forEach((line, i) => {
    const r = launch(SCRIPT, input(`R${i}`, line, 'PreToolUse'), d);
    ok(`ended at the limit, a read-only line still runs: ${line}`, r.status === 0, `${r.status} ${r.stderr}`);
  });
  MAY_WRITE.forEach((line, i) => {
    const r = launch(SCRIPT, input(`W${i}`, line, 'PreToolUse'), d);
    ok(`ended at the limit, a line that may write is refused: ${line}`, r.status === 2, `${r.status} ${r.stderr}`);
  });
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
  const { snapshotSlot, pendingHandWrites } = await import('../lib/hand-writes.mjs');
  const { readTurnRecords, readTurnState, writeTurnState, stateDir } = await import('../lib/turn-state.mjs');
  const { gitRoot } = await import('../lib.mjs');
  const { isInertCommand } = await import('../lib/inert-command.mjs');

  ok('the launcher\'s ledger entry holds the verdict only, never the command',
    !JSON.stringify(readTurnRecords(gitRoot(repo), 'handwrites-S1')).includes('scratch.js') && readTurnRecords(gitRoot(repo), 'handwrites-S1').some((r) => r.op === 'unjudged'));

  // A snapshot left with no Post: a call that may still be running holds what changed since, until a tool write confirms the
  // content; an older one is compared once and its changes become ordinary flags.
  const orphan = fresh();
  const root = gitRoot(orphan);
  const slot = snapshotSlot('O1', 'slow');
  spawnHook(SCRIPT, input('O1', 'node scratch.js', 'PreToolUse'), orphan);
  writeFileSync(join(orphan, 'src', 'a.mjs'), A9);
  const young = commit(orphan, 'O1', ['src/a.mjs']);
  ok('a call that may still be running holds a committed file changed since its snapshot', young.out.includes('KIT-T706') && /could not finish/.test(young.out), young.out);
  ok('and a file unchanged since it commits', !commit(orphan, 'O1', ['src/b.mjs']).out.includes('KIT-T706'));
  const edit = { session_id: 'O1', tool_input: { file_path: join(orphan, 'src', 'a.mjs'), content: A9 } };
  spawnHook('pre-write.mjs', edit, orphan);
  ok('a clear alone excuses nothing while the call may still run', commit(orphan, 'O1', ['src/a.mjs']).out.includes('KIT-T706'));
  spawnHook('tool-write-record.mjs', { ...edit, hook_event_name: 'PostToolUse', tool_response: {} }, orphan);
  ok('a re-save the tool confirmed, content still on disk, releases it', !commit(orphan, 'O1', ['src/a.mjs']).out.includes('KIT-T706'));
  ok('and the snapshot stays for the call that may still end', readTurnState(root, slot) !== null);

  const AGE_MS = 30 * 60000;
  const aged = fresh();
  spawnHook(SCRIPT, input('A1', 'node scratch.js', 'PreToolUse'), aged);
  writeFileSync(join(aged, 'src', 'a.mjs'), A9);
  const agedSlot = snapshotSlot('A1', 'slow');
  writeTurnState(gitRoot(aged), { ...readTurnState(gitRoot(aged), agedSlot), ts: Date.now() - AGE_MS }, agedSlot);
  ok('a snapshot nothing can still own holds what changed since it', commit(aged, 'A1', ['src/a.mjs']).out.includes('KIT-T706'));
  ok('and is settled once: its snapshot is gone', readTurnState(gitRoot(aged), agedSlot) === null);
  ok('a re-save through Edit then clears it', spawnHook('pre-write.mjs', { session_id: 'A1', tool_input: { file_path: join(aged, 'src', 'a.mjs'), content: A9 } }, aged).status === 0
    && !commit(aged, 'A1', ['src/a.mjs']).out.includes('KIT-T706'));

  // A snapshot that Pre did not stamp as a write-capable call's (a reader's, from before Pre skipped them) holds nothing and goes.
  const legacy = fresh();
  spawnHook(SCRIPT, input('L1', 'node scratch.js', 'PreToolUse'), legacy);
  writeFileSync(join(legacy, 'src', 'a.mjs'), A9);
  const legacySlot = snapshotSlot('L1', 'slow');
  const { canWrite, ...unstamped } = readTurnState(gitRoot(legacy), legacySlot);
  ok('CONTROL: Pre stamps a write-capable call\'s snapshot', canWrite === true);
  writeTurnState(gitRoot(legacy), { ...unstamped, ts: Date.now() - AGE_MS }, legacySlot);
  ok('an aged snapshot with no stamp holds nothing, and is dropped', !commit(legacy, 'L1', ['src/a.mjs']).out.includes('KIT-T706') && readTurnState(gitRoot(legacy), legacySlot) === null);

  // A comparison that could not run keeps the snapshot and holds the commit's source files; it is not settled by default.
  const blind = fresh();
  spawnHook(SCRIPT, input('B1', 'node scratch.js', 'PreToolUse'), blind);
  writeFileSync(join(blind, 'src', 'a.mjs'), A9);
  const blindSlot = snapshotSlot('B1', 'slow');
  writeTurnState(gitRoot(blind), { ...readTurnState(gitRoot(blind), blindSlot), ts: Date.now() - AGE_MS }, blindSlot);
  const blindRoot = gitRoot(blind);
  process.env.GIT_DIR = join(blind, 'no-such-git-dir');
  let heldBlind = [];
  try { heldBlind = pendingHandWrites(blindRoot, 'B1', ['src/a.mjs']); } catch { heldBlind = ['threw']; }
  delete process.env.GIT_DIR;
  ok('a comparison that cannot run holds the file and keeps the snapshot', heldBlind.includes('src/a.mjs') && readTurnState(gitRoot(blind), blindSlot) !== null, JSON.stringify(heldBlind));
  ok('and the next commit, with git back, settles it', commit(blind, 'B1', ['src/a.mjs']).out.includes('KIT-T706') && readTurnState(gitRoot(blind), blindSlot) === null);

  // A snapshot that never captured a tree is never dropped: every commit's source files hold until a tool write confirmed after it.
  const noTree = fresh();
  writeFileSync(join(noTree, 'src', 'a.mjs'), A9);
  writeFileSync(join(noTree, 'src', 'b.mjs'), 'export const b = 9;\n');
  const noTreeSlot = snapshotSlot('N1', 'slow');
  writeTurnState(gitRoot(noTree), { failed: 'git died', canWrite: true, ts: Date.now() - AGE_MS }, noTreeSlot);
  ok('a snapshot with no tree holds the commit\'s source files', commit(noTree, 'N1', ['src/a.mjs']).out.includes('KIT-T706'));
  ok('and a later commit of another source file, and the same one again', commit(noTree, 'N1', ['src/b.mjs']).out.includes('KIT-T706') && commit(noTree, 'N1', ['src/a.mjs']).out.includes('KIT-T706')
    && readTurnState(gitRoot(noTree), noTreeSlot) !== null);
  const noTreeEdit = { session_id: 'N1', tool_input: { file_path: join(noTree, 'src', 'a.mjs'), content: A9 } };
  spawnHook('pre-write.mjs', noTreeEdit, noTree);
  ok('a pre-write alone releases nothing', commit(noTree, 'N1', ['src/a.mjs']).out.includes('KIT-T706'));
  spawnHook('tool-write-record.mjs', { ...noTreeEdit, hook_event_name: 'PostToolUse', tool_response: {} }, noTree);
  ok('a tool write confirmed after the call releases that file only', !commit(noTree, 'N1', ['src/a.mjs']).out.includes('KIT-T706') && commit(noTree, 'N1', ['src/b.mjs']).out.includes('KIT-T706'));

  // Pre refuses a call that can write when its snapshot cannot be kept: no state folder means no check.
  const linkedState = join(tmpDir('hw-nokeep-'), 'state');
  symlinkSync(tmpDir('hw-nokeep-real-'), linkedState, 'junction');
  const unkept = spawnSync(process.execPath, [hookFile(SCRIPT)], {
    input: JSON.stringify(input('K1', 'node scratch.js', 'PreToolUse')), cwd: fresh(), encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_TURN_STATE: linkedState }, timeout: OUTER_MS,
  });
  ok('a call that can write is refused when its snapshot cannot be kept', unkept.status === 2 && /cannot be kept/.test(unkept.stderr), `${unkept.status} ${unkept.stderr}`);
  const unkeptReader = spawnSync(process.execPath, [hookFile(SCRIPT)], {
    input: JSON.stringify(input('K2', 'q code x', 'PreToolUse')), cwd: fresh(), encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_TURN_STATE: linkedState }, timeout: OUTER_MS,
  });
  ok('CONTROL: a reader needs no snapshot and passes', unkeptReader.status === 0, `${unkeptReader.status} ${unkeptReader.stderr}`);

  // Many left-behind snapshots (every failed call used to leave one) cost one comparison, not one each.
  const MANY = 60;
  const crowd = fresh();
  spawnHook(SCRIPT, input('M0', 'node scratch.js', 'PreToolUse'), crowd);
  const base = readTurnState(gitRoot(crowd), snapshotSlot('M0', 'slow'));
  for (let i = 0; i < MANY; i++) writeTurnState(gitRoot(crowd), { ...base, ts: Date.now() - AGE_MS - i }, snapshotSlot('M0', `old${i}`));
  writeFileSync(join(crowd, 'src', 'a.mjs'), A9);
  const crowded = Date.now();
  ok('many left-behind snapshots hold the changed file', commit(crowd, 'M0', ['src/a.mjs']).out.includes('KIT-T706'));
  const SETTLE_BUDGET_MS = 60000;
  ok(`and are all settled inside ${SETTLE_BUDGET_MS} ms`, Date.now() - crowded < SETTLE_BUDGET_MS && !readTurnState(gitRoot(crowd), snapshotSlot('M0', `old${MANY - 1}`)), `${Date.now() - crowded} ms`);

  // A failed call is judged when it ends.
  const failedRepo = fresh();
  spawnHook(SCRIPT, input('F1', 'node scratch.js', 'PreToolUse'), failedRepo);
  writeFileSync(join(failedRepo, 'src', 'a.mjs'), A9);
  const failedPost = spawnHook(SCRIPT, { ...input('F1', 'node scratch.js', 'PostToolUseFailure'), tool_response: undefined }, failedRepo);
  ok('a failed call that wrote source is reported when it ends, and leaves no snapshot', failedPost.status === 2 && /HAND WRITE/.test(failedPost.stderr)
    && readTurnState(gitRoot(failedRepo), snapshotSlot('F1', 'slow')) === null, `${failedPost.status} ${failedPost.stderr}`);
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
  const READERS = ['code-graph --query defines x', 'code-graph surface hooks/lib/hand-writes.mjs', 'gate-strictness mark x stopped "y"', 'cap bug "x" --project claude-kit', 't notes KIT-T1 "x"', 'q code x', 'asked list', 'builds --status'];
  ok('the kit verbs and readers are inert', READERS.every((c) => isInertCommand(c, { root: gitRoot(reader) })), READERS.filter((c) => !isInertCommand(c, { root: gitRoot(reader) })).join('; '));
  ok('CONTROL: an unknown script is not', !isInertCommand('node scratch.js', { root: gitRoot(reader) }));
  const NOT_VERBS = ['./t show X', './t.mjs status X', 'scripts/q.mjs code x', 'node scripts/q.mjs code x', 'tools/gate-strictness mark x stopped y', '/tmp/cap bug x', 'q.mjs code x',
    'code-graph --out src/a.rs', 'code-graph --out=src/a.rs surface', './code-graph --query defines x', 'node code-graph.mjs --out src/a.rs', 'gate-strictness mark x stopped y > src/a.mjs', 'cap bug x > src/a.rs'];
  ok('CONTROL: a path to a file of the project, or code-graph, is no kit verb', NOT_VERBS.every((c) => !isInertCommand(c, { root: gitRoot(reader) })), NOT_VERBS.filter((c) => isInertCommand(c, { root: gitRoot(reader) })).join('; '));

  // KIT-T1948: a state folder that is a link (a planted name in a shared temp folder) is neither read nor written.
  const real = tmpDir('hw-real-');
  const link = join(tmpDir('hw-link-'), 'state');
  symlinkSync(real, link, 'junction');
  process.env.CLAUDE_KIT_TURN_STATE = link;
  writeTurnState(gitRoot(reader), { a: 1 }, 'linked');
  ok('a state folder that is a link takes no write and gives no read', readdirSync(real).length === 0 && readTurnState(gitRoot(reader), 'linked') === null);
  process.env.CLAUDE_KIT_TURN_STATE = state;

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
