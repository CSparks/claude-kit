// hand-write-detect and a Codex session writing in the same checkout (KIT-T735). Codex runs outside the Claude hooks, so its
// writes are in no accepted-writes ledger; its rollout logs each patch. A change that the patches logged during the call fully
// account for is not the call's. A hand write by the call, alone or on the same file as a patch, is still blamed.
// Run: node hooks/hand-write-codex-writes.test.mjs

import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawn } from 'node:child_process';
import { setTimeout as pause } from 'node:timers/promises';

import { ENV, cleanup, git, reporter, hookFile } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-codex-writes');

const MINUTE_MS = 60000;
const RECORD_DELAY_MS = 700;
// Shorter than the longest wait for a Codex record, so an unbounded wait is ended by the launcher.
const TIGHT_LIMIT_MS = 7000;
const RECORD_WITHIN_MS = 6000;
const POLL_MS = 100;

try {
  const { state, codexHome, spawnHook, spawnHookAsync, call, commit, fresh } = handWriteHarness();
  const sessions = join(codexHome, 'sessions', '2026', '12', '14');
  mkdirSync(sessions, { recursive: true });

  let serial = 0;
  const row = (type, payload, at = Date.now()) => `${JSON.stringify({ timestamp: new Date(at).toISOString(), type, payload })}\n`;
  // A Codex session of the checkout `d`; `.change` logs one finished patch, `.open` a tool call still running.
  const codex = (d) => {
    const file = join(sessions, `rollout-${++serial}.jsonl`);
    writeFileSync(file, row('session_meta', { cwd: d }, Date.now() - MINUTE_MS));
    return {
      open: () => appendFileSync(file, row('response_item', { type: 'custom_tool_call', call_id: `c${serial}`, name: 'exec', input: 'patch' })),
      change: (rel, change, { status = 'completed', at } = {}) => appendFileSync(file, row('event_msg', {
        type: 'item_completed',
        item: { type: 'FileChange', status, changes: { [join(d, rel)]: change } },
      }, at)),
    };
  };
  const update = (diff) => ({ type: 'update', unified_diff: diff, move_path: null });
  const set = (name, from, to) => update(`@@ -1 +1 @@\n-export const ${name} = ${from};\n+export const ${name} = ${to};\n`);
  const put = (d, rel, text) => writeFileSync(join(d, rel), text);
  const A9 = 'export const a = 9;\n';
  const B9 = 'export const b = 9;\n';
  const patchA = (d, session) => { put(d, 'src/a.mjs', A9); session.change('src/a.mjs', set('a', 1, 9)); };

  const run = (command, action, arrange = () => {}) => {
    const d = fresh();
    arrange(d);
    const session = codex(d);
    const sid = `S${serial}`;
    const r = call(d, sid, command, () => action(d, session));
    return { d, r, sid, blames: (rel) => r.status === 2 && r.stderr.includes(rel) };
  };
  const clean = ({ r }) => r.status === 0 && !r.stderr.includes('HAND WRITE');

  const READ_ONLY = 'node target/scratch/read.mjs';
  const quiet = run(READ_ONLY, patchA);
  ok('a read-only script is not blamed for a file Codex patched during it', clean(quiet), quiet.r.stderr);
  const held = commit(quiet.d, quiet.sid, ['src/a.mjs']).out;
  ok('and the file stays held at commit: a Codex record silences the block, never the commit (KIT-T1945)', held.includes('KIT-T706'));
  ok('the refusal says the file is a Codex session\'s: leave it out of the commit, or re-save it to take it over',
    /Codex patch record/.test(held) && /commit your own paths by name/.test(held) && /re-save it through Edit or Write/.test(held) && !/written by a shell call/.test(held), held);
  const forged = run('node forge.js', (d) => { put(d, 'src/a.mjs', A9); codex(d).change('src/a.mjs', set('a', 1, 9)); });
  ok('KIT-T1945: a call that writes a file and forges a rollout for it gains no commit', commit(forged.d, forged.sid, ['src/a.mjs']).out.includes('KIT-T706'));
  const dirty = run(READ_ONLY, (d, s) => { put(d, 'src/a.mjs', A9); s.change('src/a.mjs', set('a', 5, 9)); },
    (d) => put(d, 'src/a.mjs', 'export const a = 5;\n'));
  ok('the same for a file already dirty before the call', clean(dirty), dirty.r.stderr);
  const crlf = run(READ_ONLY, (d, s) => { put(d, 'src/a.mjs', 'export const a = 9;\r\n'); s.change('src/a.mjs', set('a', 1, 9)); });
  ok('the same when the file carries CRLF endings', clean(crlf), crlf.r.stderr);
  const added = run(READ_ONLY, (d, s) => { put(d, 'src/new.mjs', A9); s.change('src/new.mjs', { type: 'add', content: A9 }); });
  ok('a file Codex added during the call is not blamed', clean(added), added.r.stderr);
  const twice = run(READ_ONLY, (d, s) => {
    patchA(d, s);
    put(d, 'src/a.mjs', 'export const a = 11;\n');
    s.change('src/a.mjs', set('a', 9, 11));
  });
  ok('two patches of one file during the call are both undone', clean(twice), twice.r.stderr);
  const both = run(READ_ONLY, (d, s) => {
    put(d, 'src/new.mjs', 'export const a = 1;\n');
    s.change('src/new.mjs', { type: 'add', content: 'export const a = 1;\n' });
    put(d, 'src/new.mjs', A9);
    s.change('src/new.mjs', set('a', 1, 9));
  });
  ok('a file Codex added and then patched is not blamed', clean(both), both.r.stderr);

  const HAND = [
    ['node -e', `node -e "require('fs').writeFileSync('src/b.mjs','x')"`],
    ['a heredoc', "cat > src/b.mjs <<'EOF'\nexport const b = 9;\nEOF"],
    ['a redirect', 'echo "export const b = 9;" > src/b.mjs'],
    ['sed -i', 'sed -i s/2/9/ src/b.mjs'],
    ['an opaque script', 'node scratch.js'],
  ];
  for (const [name, command] of HAND) {
    const hand = run(command, (d, s) => { patchA(d, s); put(d, 'src/b.mjs', B9); });
    ok(`CONTROL: ${name} writing beside a Codex patch is blamed for its own file only`, hand.blames('src/b.mjs') && !hand.r.stderr.includes('src/a.mjs'), hand.r.stderr);
  }

  const after = run('node scratch.js', (d, s) => { patchA(d, s); put(d, 'src/a.mjs', 'export const a = 12;\n'); });
  ok('CONTROL: a rewrite after Codex\'s patch of the same file is blamed', after.blames('src/a.mjs'));
  const LINES = 'one();\ntwo();\nthree();\n';
  const under = run('node scratch.js', (d, s) => {
    put(d, 'src/c.mjs', 'mine();\ntwo();\nthree();\n');
    put(d, 'src/c.mjs', 'mine();\ntwo();\ntheirs();\n');
    s.change('src/c.mjs', update('@@ -3 +3 @@\n-three();\n+theirs();\n'));
  }, (d) => { put(d, 'src/c.mjs', LINES); git(['add', '-A'], d); git(['commit', '-q', '-m', 'lines'], d); });
  ok('CONTROL: a hand write under a Codex patch of another line in the same file is blamed', under.blames('src/c.mjs'), under.r.stderr);
  const stale = run('node scratch.js', (d, s) => { put(d, 'src/a.mjs', A9); s.change('src/a.mjs', set('a', 1, 9), { at: Date.now() - MINUTE_MS }); });
  ok('CONTROL: a patch logged before the call excuses nothing', stale.blames('src/a.mjs'));
  const plain = commit(stale.d, stale.sid, ['src/a.mjs']).out;
  ok('CONTROL: a real hand write is refused as a shell write, with no word of Codex', /written by a shell call/.test(plain) && !/Codex/.test(plain), plain);
  const failed = run('node scratch.js', (d, s) => { put(d, 'src/a.mjs', A9); s.change('src/a.mjs', set('a', 1, 9), { status: 'failed' }); });
  ok('CONTROL: a failed patch excuses nothing', failed.blames('src/a.mjs'));
  const other = run('node scratch.js', (d, s) => { put(d, 'src/a.mjs', A9); s.change('src/a.mjs', set('a', 1, 8)); });
  ok('CONTROL: a patch whose lines are not on disk excuses nothing', other.blames('src/a.mjs'));
  const elsewhere = run('node scratch.js', (d, s) => { put(d, 'src/b.mjs', B9); s.change('src/a.mjs', set('b', 2, 9)); });
  ok('CONTROL: a patch of another path excuses nothing', elsewhere.blames('src/b.mjs'));
  const overAdd = run('node scratch.js', (d, s) => { put(d, 'src/a.mjs', A9); s.change('src/a.mjs', { type: 'add', content: A9 }); });
  ok('CONTROL: an add over a file that existed before the call excuses nothing', overAdd.blames('src/a.mjs'));

  // A patch still being applied when the call ends: its record arrives while the hook waits, or never.
  const lagged = async (lands) => {
    const d = fresh();
    const session = codex(d);
    const sid = `L${serial}`;
    const input = { session_id: sid, tool_use_id: 'lag', tool_input: { command: 'node target/scratch/read.mjs' } };
    spawnHook('hand-write-detect.mjs', { ...input, hook_event_name: 'PreToolUse' }, d);
    session.open();
    put(d, 'src/a.mjs', A9);
    const post = spawnHookAsync('hand-write-detect.mjs', { ...input, hook_event_name: 'PostToolUse', tool_response: {} }, d);
    if (lands) setTimeout(() => session.change('src/a.mjs', set('a', 1, 9)), RECORD_DELAY_MS);
    return post;
  };
  const arrived = await lagged(true);
  ok('a patch logged while the hook waits for it is not blamed on the call', arrived.status === 0, arrived.stderr);
  const never = await lagged(false);
  ok('CONTROL: an open Codex call that logs nothing leaves the change blamed, and the message says Codex is writing',
    never.status === 2 && never.stderr.includes('src/a.mjs') && /Codex session/.test(never.stderr), never.stderr);
  ok('the block gives the same remedy as the commit refusal, and no longer says never to re-save',
    /commit your own paths by name/.test(never.stderr) && /re-save it through Edit or Write/.test(never.stderr) && !/do not re-save/.test(never.stderr), never.stderr);

  // KIT-T1945: the hook runs under compat-run's time limit, and a hook it ends fails open.
  const hookEnv = (extra) => ({ ...ENV, CLAUDE_KIT_TURN_STATE: state, CODEX_HOME: codexHome, ...extra });
  const startPost = (script, args, extra) => {
    const d = fresh();
    const sid = `T${++serial}`;
    const input = { session_id: sid, tool_use_id: 'slow', tool_input: { command: 'node scratch.js' } };
    spawnHook('hand-write-detect.mjs', { ...input, hook_event_name: 'PreToolUse' }, d);
    codex(d).open();
    put(d, 'src/a.mjs', A9);
    const child = spawn(process.execPath, [hookFile(script), ...args], { cwd: d, env: hookEnv(extra) });
    let stderr = '';
    child.stderr.on('data', (chunk) => { stderr += chunk; });
    const closed = new Promise((resolve) => { child.on('close', (status) => resolve({ status, stderr })); });
    child.stdin.end(JSON.stringify({ ...input, hook_event_name: 'PostToolUse', tool_response: {} }));
    return { d, sid, child, closed };
  };

  const tight = startPost('compat-run.mjs', ['hand-write-detect.mjs'], {
    CLAUDE_KIT_HOOK_LIMIT_MS: String(TIGHT_LIMIT_MS), CLAUDE_KIT_WRITE_SETTLE_MS: String(MINUTE_MS),
  });
  const inTime = await tight.closed;
  ok('KIT-T1945: a hand write beside a busy Codex session is still reported inside the hook\'s time limit',
    inTime.status === 2 && inTime.stderr.includes('src/a.mjs') && !inTime.stderr.includes('failing open'), inTime.stderr);

  const killed = startPost('hand-write-detect.mjs', [], {
    CLAUDE_KIT_HOOK_LIMIT_MS: String(MINUTE_MS), CLAUDE_KIT_WRITE_SETTLE_MS: String(MINUTE_MS),
  });
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const { handWrites } = await import('../lib/hand-writes.mjs');
  const { gitRoot } = await import('../lib.mjs');
  const until = Date.now() + RECORD_WITHIN_MS;
  while (!handWrites(gitRoot(killed.d), killed.sid).has('src/a.mjs') && Date.now() < until) await pause(POLL_MS);
  killed.child.kill();
  await killed.closed;
  ok('KIT-T1945: a hook killed while it waits has already recorded the file, so the commit is refused',
    commit(killed.d, killed.sid, ['src/a.mjs']).out.includes('KIT-T706'));
} finally {
  cleanup();
}
done();
