#!/usr/bin/env node
// Tests for the kit-bug pipeline (KIT-T286): deduped tickets in the kit store from q misses,
// grep-after-empty-q, hook crashes and `cap bug`; orient lists the open ones.
// Run: node scripts/kit-bug.test.mjs

import { copyFileSync, mkdirSync, readFileSync, readdirSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { adopted, cleanup, hook, script, tmpDir } from '../hooks/test-harness.mjs';

const KIT = join(dirname(fileURLToPath(import.meta.url)), '..');
const store = tmpDir('kit-store-');
mkdirSync(join(store, '.ai', 'tickets'), { recursive: true });
copyFileSync(join(KIT, '.ai', 'config.yml'), join(store, '.ai', 'config.yml'));
const env = { CLAUDE_KIT_BUG_STORE: store, CLAUDE_KIT_TURN_STATE: tmpDir('kit-turn-'), CLAUDE_KIT_SEARCH_LOG_DIR: tmpDir('kit-slog-') };
process.env.CLAUDE_KIT_BUG_STORE = store;
const { fileKitBug, fileProcessFailure, filingNote, openKitBugs, openKitBugPage, kitStoreRoot, kitBugBlock, STANDING_KIT_AGENT } = await import('./kit-bug.mjs');
const { reportHookCrash } = await import('../hooks/legacy/compat-core.mjs');

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}
const tickets = () => readdirSync(join(store, '.ai', 'tickets')).filter((n) => n.endsWith('.md'));
const read = (n) => readFileSync(join(store, '.ai', 'tickets', n), 'utf8');

await test('fileKitBug creates a labelled ticket carrying its shape', () => {
  const r = fileKitBug({ shape: 'q-gap:verb:nope', title: 'q gap: unknown query nope', detail: 'q nope x', project: 'game' });
  assert.equal(r.created, true);
  const text = read(tickets()[0]);
  assert.match(text, /^labels: \[kit-bug\]$/m);
  assert.match(text, /kit-bug-shape: q-gap:verb:nope/);
  assert.match(text, /first seen in game/);
});

await test('a long capture lands in the ticket Description whole', () => {
  const body = Array.from({ length: 60 }, (_, i) => `clause-${i} of the capture`).join(', ') + '.\nsecond line stays';
  const r = fileKitBug({ shape: 'long:capture', title: 'long capture', detail: body });
  assert.equal(r.created, true);
  const text = read(tickets().find((n) => /long:capture/.test(read(n))));
  assert.ok(body.length > 1000 && text.includes(body), 'full text, newlines kept');
});

await test('a title past 140 characters is cut at the end of a sentence, else at a word; the whole title opens the Description', () => {
  const sentence = 'The cargo wrapper calls itself without end and uses up the memory of the machine.';
  const title = `${sentence} At 22:57 road-generator ran a command that became a chain of about 1,800 processes for six minutes`;
  assert.ok(title.length > 140);
  fileKitBug({ shape: 'title:sentence', title, detail: 'x' });
  const text = read(tickets().find((n) => /title:sentence/.test(read(n))));
  assert.match(text, new RegExp(`^title: ${sentence.replace(/\./g, '\\.')}$`, 'm'));
  assert.ok(text.includes(`${title}\n\nx`), 'the whole title leads the body');
  const words = `${'plainword '.repeat(20)}and more words after the cut`;
  fileKitBug({ shape: 'title:word', title: words, detail: words });
  const cut = /^title: (.*)$/m.exec(read(tickets().find((n) => /title:word/.test(read(n)))))[1];
  assert.ok(cut.length <= 140 && /plainword…$/.test(cut), `cut at a word: ${cut}`);
});

await test('the same shape recurs into the open ticket instead of a new one', () => {
  const before = tickets().length;
  const r = fileKitBug({ shape: 'q-gap:verb:nope', title: 'q gap: unknown query nope', detail: 'q nope y', project: 'other' });
  assert.equal(r.created, false);
  assert.equal(tickets().length, before);
  assert.match(read(tickets()[0]), /seen again in other: q nope y/);
});

await test('a different shape is a new ticket; a closed one is filed again', () => {
  assert.equal(fileKitBug({ shape: 'other:shape', title: 'another gap', detail: 'd' }).created, true);
  const first = tickets()[0];
  writeFileSync(join(store, '.ai', 'tickets', first), read(first).replace(/^status: todo$/m, 'status: review'));
  assert.equal(fileKitBug({ shape: 'q-gap:verb:nope', title: 'again', detail: 'd' }).created, true);
});

await test('openKitBugs lists open kit-bug tickets, skips ones an agent is doing', () => {
  const open = openKitBugs();
  assert.ok(open.length >= 2 && open.every((b) => b.id && b.title));
  const doing = tickets().find((n) => /other:shape/.test(read(n)));
  writeFileSync(join(store, '.ai', 'tickets', doing), read(doing).replace(/^status: todo$/m, 'status: doing'));
  assert.ok(!openKitBugs().some((b) => b.title === 'another gap'));
});

await test('a doing ticket untouched past the claim window belongs to a dead agent and lists again (KIT-T768)', () => {
  const doing = tickets().find((n) => /other:shape/.test(read(n)));
  const path = join(store, '.ai', 'tickets', doing);
  assert.ok(!openKitBugs().some((b) => b.title === 'another gap'), 'control: a fresh claim holds');
  const stale = new Date(Date.now() - 5 * 60 * 60 * 1000);
  utimesSync(path, stale, stale);
  assert.ok(openKitBugs().some((b) => b.title === 'another gap'));
  const now = new Date();
  utimesSync(path, now, now);
  assert.ok(!openKitBugs().some((b) => b.title === 'another gap'), 'touching the ticket renews the claim');
});

await test('a rolling queue ticket is filed once, its body rewritten in place, and orient still lists it as queued (KIT-D121)', async () => {
  const { rollKitQueueTicket } = await import('./kit-queue-ticket.mjs');
  const roll = (detail, extra = {}) => rollKitQueueTicket({ shape: 'broker-sinks:p/lane', title: 'time sinks: p/lane', detail, project: 'p', ...extra });
  const made = roll('1. crate a 5 min');
  assert.equal(made.created, true);
  const again = roll('1. crate b 7 min');
  assert.deepEqual([again.created, again.id], [false, made.id]);
  const mine = tickets().filter((n) => /broker-sinks:p\/lane/.test(read(n)));
  assert.equal(mine.length, 1, 'one ticket, not one per tick');
  const text = read(mine[0]);
  assert.match(text, /^labels: \[kit-bug, kit-queue\]$/m);
  assert.match(text, /1\. crate b 7 min/);
  assert.ok(!/crate a 5 min/.test(text), 'the earlier ranking is replaced, not appended');
  assert.equal(openKitBugs(50).find((b) => b.id === made.id)?.queued, true, 'orient lists it, flagged as queue-owned');
  assert.equal(roll('nothing', { shape: 'broker-sinks:q/none', create: false }), null, 'create:false never opens a ticket');
  assert.ok(!tickets().some((n) => /broker-sinks:q\/none/.test(read(n))));
});

await test('without a kit store nothing is filed', () => {
  const saved = process.env.CLAUDE_KIT_BUG_STORE;
  process.env.CLAUDE_KIT_BUG_STORE = join(store, 'missing');
  assert.equal(kitStoreRoot(), null);
  assert.equal(fileKitBug({ shape: 'x', title: 'x', detail: 'x' }), null);
  process.env.CLAUDE_KIT_BUG_STORE = saved;
});

await test('q on an unknown query files a gap and says so', () => {
  const r = script('q.mjs', ['frobnicate', 'KIT-T1'], store, env);
  assert.equal(r.code, 1);
  assert.match(r.err, /unknown query 'frobnicate'.*Filed as KIT-T\d+ \(kit-bug\)/);
  assert.ok(tickets().some((n) => /^kit-bug-shape: q-gap:verb$/m.test(read(n))));
  assert.ok(!tickets().some((n) => /frobnicate/.test(n + read(n))), 'the ticket is public: it holds nothing that was typed');
  const n = tickets().length;
  script('q.mjs', ['frobnicate', 'again'], store, env);
  assert.equal(tickets().length, n, 'a repeat dedups');
});

await test('q on an unsupported flag files a gap and exits 1', () => {
  const r = script('q.mjs', ['open', 'zzsecret', '--bogus-flag'], store, env);
  assert.equal(r.code, 1);
  assert.match(r.err, /does not take --bogus-flag.*Filed as KIT-T\d+/);
  assert.ok(tickets().some((n) => /^kit-bug-shape: q-gap:flag:open$/m.test(read(n))));
  assert.ok(!tickets().some((n) => /bogus-flag|zzsecret/.test(n + read(n))));
});

await test('q code answers a wrongly written flag with the right one and files nothing (KIT-T2309)', () => {
  const n = tickets().length;
  const inProcess = { ...env, CLAUDE_KIT_Q_SERVER: 'off' };
  for (const [flag, answer] of [
    ['-w=false', /-w is a switch and takes no value.*leave it out/],
    ['--regex=true', /--regex is a switch and takes no value/],
    ['-C=2', /write `-C 2`/],
    ['--ignore-case', /use -i/],
    ['--word-regexp', /use -w/],
    ['--context=3', /use -C N/],
  ]) {
    const r = script('q.mjs', ['code', 'kit', flag], store, inProcess);
    assert.match(r.out + r.err, answer, flag);
    assert.doesNotMatch(r.out + r.err, /Filed as/, flag);
  }
  assert.equal(tickets().length, n);
  const real = script('q.mjs', ['code', 'kit', '--bogus=1'], store, inProcess);
  assert.match(real.out + real.err, /does not take --bogus=1.*Filed as KIT-T\d+/);
  assert.equal(tickets().length, n + 1, 'a flag q has no form of is still a gap');
});

await test('q <verb> --help prints that verb\'s usage, exits 0 and files nothing (KIT-T338)', () => {
  const n = tickets().length;
  for (const [verb, first] of [['code', /^ {2}code <text> \[filters\]/], ['sym', /^ {2}sym \[<name>\]/], ['file', /^ {2}file <substring\|glob>/], ['open', /^ {2}open \[scope\]/]]) {
    const r = script('q.mjs', [verb, '--help'], store, { ...env, CLAUDE_KIT_Q_SERVER: 'off' });
    assert.equal(r.code, 0, verb);
    assert.match(r.out, first, verb);
    assert.doesNotMatch(r.out, /^usage:/m, `${verb} prints its own entry, not the whole surface`);
  }
  assert.equal(tickets().length, n);
});

await test('q <unknown verb> --help prints the whole surface', () => {
  const r = script('q.mjs', ['frobnicate', '--help'], store, { ...env, CLAUDE_KIT_Q_SERVER: 'off' });
  assert.equal(r.code, 0);
  assert.match(r.out, /^usage: q\.mjs/);
});

await test('q with supported flags files nothing', () => {
  const n = tickets().length;
  script('q.mjs', ['fts', '--scope', 'all', 'zzzz'], store, env);
  assert.equal(tickets().length, n);
});

const repo = tmpDir('game-');
const post = (tool, input, response) => hook('search-telemetry.mjs', { tool_name: tool, tool_input: input, tool_response: response, session_id: 's' }, repo, env);
await test('a grep right after an empty q on overlapping terms files a gap that names the verb and no term', async () => {
  const { execFileSync } = await import('node:child_process');
  execFileSync('git', ['init', '-q'], { cwd: repo });
  const n = tickets().length;
  post('Bash', { command: 'node q.mjs fts sleepwake rings' }, { stdout: '(no results)\n' });
  post('Bash', { command: 'rg -t rust sleepwake crates' }, { stdout: 'x' });
  assert.equal(tickets().length, n + 1);
  assert.ok(tickets().some((n2) => /grep-after-empty-q:fts/.test(read(n2))));
  assert.ok(!tickets().some((n2) => /sleepwake/.test(n2 + read(n2))));
});
await test('a q code miss that prints only the not-indexed hint still counts as empty for the grep that follows (KIT-T749)', () => {
  const n = tickets().length;
  post('Bash', { command: 'node q.mjs code JUCE_DIRECT2D --kind config' }, { stdout: 'NOT searched: gitignored build directories and trees outside the repo are not indexed; search one with --dir <path>\n' });
  post('Bash', { command: 'grep -r JUCE_DIRECT2D C:/JUCE' }, { stdout: 'x' });
  assert.equal(tickets().length, n + 1);
});
await test('a grep on unrelated terms, or after a q that answered, files nothing', () => {
  const n = tickets().length;
  post('Bash', { command: 'node q.mjs fts alphabeta' }, { stdout: '(no results)\n' });
  post('Bash', { command: 'rg -t rust gammadelta crates' }, { stdout: 'x' });
  post('Bash', { command: 'node q.mjs fts epsilonzeta' }, { stdout: 'ST-T1  something' });
  post('Bash', { command: 'rg -t rust epsilonzeta crates' }, { stdout: 'x' });
  assert.equal(tickets().length, n);
});

await test('a crashing hook files a hook-error ticket; a clean block (exit 2) does not', async () => {
  const n = tickets().length;
  await reportHookCrash('pre-write.mjs', [{ status: 2, stderr: 'BLOCKED' }]);
  assert.equal(tickets().length, n);
  await reportHookCrash('pre-write.mjs', [{ status: 1, stderr: 'TypeError: boom' }]);
  assert.equal(tickets().length, n + 1);
  assert.ok(tickets().some((t) => /hook-error:pre-write.mjs/.test(read(t))));
  await reportHookCrash('lint.mjs', [{ status: 0, stderr: '[lint] internal error — failing open: x' }]);
  assert.equal(tickets().length, n + 2);
});

await test('cap bug into the kit store becomes a kit-bug ticket, not an inbox note', () => {
  const n = tickets().length;
  const r = script('cap.mjs', ['bug', 'hook misfires on every rebase'], store, { ...env, CLAUDE_KIT_REGISTRY: join(store, 'no-registry.json') });
  assert.match(r.out, /filed KIT-T\d+ \(kit-bug\)/);
  assert.equal(tickets().length, n + 1);
  assert.equal(readdirSync(join(store, '.ai')).includes('inbox'), false);
});

await test('cap feature into the kit store becomes a kit-feature ticket (from any session)', () => {
  const n = tickets().length;
  const r = script('cap.mjs', ['feature', 'q needs a --since flag on recent'], store, { ...env, CLAUDE_KIT_REGISTRY: join(store, 'no-registry.json') });
  assert.match(r.out, /filed KIT-T\d+ \(kit-feature\)/);
  assert.equal(tickets().length, n + 1);
  const t = tickets().find((f) => /--since flag/.test(read(f)));
  assert.match(read(t), /^labels: \[kit-feature\]$/m);
  assert.match(read(t), /^type: feature$/m);
  assert.ok(openKitBugs(50).some((b) => /--since flag/.test(b.title)), 'features are listed with the bugs');
});

await test('orient lists open kit-bug tickets with the order to dispatch a fix agent for each now (KIT-D145)', () => {
  const o = adopted(false);
  const r = hook('orient.mjs', { hook_event_name: 'SessionStart' }, o, env);
  assert.match(r.out, /--- OPEN kit tickets, dispatch a fix agent for each now \(KIT-D145\): open kit-bug \/ kit-feature tickets/);
  assert.doesNotMatch(r.out, /open kit-bug[^\n]*awaiting a bill of work|raise them to the maintainer/);
  assert.match(r.out, /KIT-T\d+(?: \[\w+\])? — /);
  assert.match(r.out, /dispatch its fix the same turn, bill or no bill/, 'the kit-ticket rule is replayed with them');
});

await test('negative: no open kit tickets, no OPEN block and no policy line', () => {
  assert.deepEqual(kitBugBlock([]), []);
  assert.equal(kitBugBlock([{ id: 'KIT-T1', title: 'x' }])[1], `  ${STANDING_KIT_AGENT}`);
});

await test('kit bugs list by priority, then asked count, then newest; the block says N open, showing M', () => {
  const dir = join(store, '.ai', 'tickets');
  const stamped = (id, priority, asked, created, title) => writeFileSync(join(dir, `${id}-order.md`), ['---', `id: ${id}`, `title: ${title}`, 'type: bug', 'status: todo', `priority: ${priority}`, 'labels: [kit-bug]', `asked: ${asked}`, `created: ${created}`, '---', ''].join('\n'));
  stamped('KIT-T901', 'low', 1, '2026-01-01T00:00:00Z', 'old low');
  stamped('KIT-T902', 'low', 1, '2026-02-01T00:00:00Z', 'newer low');
  stamped('KIT-T903', 'high', 1, '2026-01-15T00:00:00Z', 'older high');
  stamped('KIT-T904', 'high', 3, '2026-01-10T00:00:00Z', 'asked high');
  stamped('KIT-T905', 'high', 1, '2026-10-29T00:00:00Z', 'newest high');
  const page = openKitBugPage(50);
  const order = page.bugs.filter((b) => /^KIT-T90/.test(b.id)).map((b) => b.id);
  assert.deepEqual(order, ['KIT-T904', 'KIT-T905', 'KIT-T903', 'KIT-T902', 'KIT-T901']);
  const block = kitBugBlock(openKitBugPage(2));
  assert.match(block[0], new RegExp(`${page.total} open, showing 2`));
  assert.match(block[0], /dispatch a fix agent for each now/);
  assert.doesNotMatch(block.join('\n'), /awaiting a bill of work|only inside a signed bill/);
  assert.doesNotMatch(block.join('\n'), /dispatch required/);
});

await test('a process failure is one ticket per gate and session; a repeat says nothing new was filed (KIT-T1733)', () => {
  const before = tickets().length;
  const first = fileProcessFailure({ gate: 'prose-ask', sessionId: 'sess-a', title: 'PROCESS FAILURE: prose ask', detail: 'What do you want?', project: 'game' });
  assert.equal(first.created, true);
  assert.match(first.note, new RegExp(`filed as a process failure in the kit store \\(${first.id}\\)`));
  const again = fileProcessFailure({ gate: 'prose-ask', sessionId: 'sess-a', title: 'PROCESS FAILURE: prose ask', detail: 'How should it sound?', project: 'game' });
  assert.equal(again.created, false);
  assert.equal(again.id, first.id);
  assert.doesNotMatch(again.note, /filed as a process failure/);
  assert.match(again.note, new RegExp(`counted on the session's open process-failure ticket ${first.id}; nothing new was filed`));
  assert.equal(tickets().length, before + 1);
  assert.match(read(tickets().find((n) => n.startsWith(`${first.id}-`))), /seen again in game: How should it sound\?/);
  assert.equal(fileProcessFailure({ gate: 'prose-ask', sessionId: 'sess-b', title: 'PROCESS FAILURE: prose ask', detail: 'x' }).created, true, 'another session files its own');
  assert.equal(filingNote(null), 'Nothing was filed in the kit store.');
});

cleanup();
