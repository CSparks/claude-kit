// Automated test for the request-capture ratchet (hooks/request-gate.mjs).
// Spins up throwaway adopted repos + fake transcripts and asserts the gate's
// branches: block on un-captured request, allow on receipt/capture/no-signal/
// stop_hook_active/missing-transcript/unadopted. Run: node hooks/request-gate.test.mjs

import { spawnSync, execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const HOOK = fileURLToPath(new URL('./request-gate.mjs', import.meta.url));
const CAPTURE_HOOK = fileURLToPath(new URL('./legacy/capture-prompt.mjs', import.meta.url));
const STORES = ['inbox', 'tickets', 'decisions', 'questions', 'notes'];
let failures = 0;

function makeRepo({ adopt = true } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'rg-'));
  execFileSync('git', ['init', '-q'], { cwd: dir });
  if (adopt) for (const s of STORES) mkdirSync(join(dir, '.ai', s), { recursive: true });
  return dir;
}

function writeTranscript(dir, userText, assistantText, userTs = '2026-01-01T00:00:00.000Z') {
  const file = join(dir, 'transcript.jsonl');
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: userText }, timestamp: userTs }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: assistantText }] } }),
  ].join('\n') + '\n');
  return file;
}

const ISOLATED = { ...process.env, CLAUDE_KIT_REGISTRY: join(mkdtempSync(join(tmpdir(), 'rg-reg-')), 'registry.json') };
function run(dir, payload, env = ISOLATED) {
  const r = spawnSync(process.execPath, [HOOK], { cwd: dir, input: JSON.stringify(payload), encoding: 'utf8', env });
  return { code: r.status, err: r.stderr || '' };
}

function capturePrompt(dir, prompt, env) {
  return spawnSync(process.execPath, [CAPTURE_HOOK], {
    cwd: dir,
    input: JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt }),
    encoding: 'utf8',
    env,
  });
}

function expect(name, actual, wanted) {
  const ok = actual === wanted;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  (exit=${actual}, want=${wanted})`);
  if (!ok) failures++;
}

// 1. request signal + no receipt + empty stores -> BLOCK (exit 2)
{
  const d = makeRepo();
  const tx = writeTranscript(d, "I'd like a command to do that in the future", 'Sure, here is the answer.', new Date().toISOString());
  expect('blocks un-captured request', run(d, { transcript_path: tx }).code, 2);
}
// 2. request signal + receipt token in reply -> ALLOW
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'can you add a questionnaire command', '→ KIT-T009 filed (todo). Done.', new Date().toISOString());
  expect('allows when reply has a receipt', run(d, { transcript_path: tx }).code, 0);
}
// 2b. the receipt sits in a narration block (the commentary Claude Code records as a signed thinking block) -> ALLOW
{
  const d = makeRepo();
  const signature = Buffer.concat([Buffer.from([8, 4, 18, 32]), Buffer.from('B\tnarration'), Buffer.from('payload')]).toString('base64');
  const file = join(d, 'narration.jsonl');
  const entry = (type, content, extra = {}) => JSON.stringify({ type, message: { role: type, content }, ...extra });
  const lines = (blocks) => [entry('user', 'can you add a questionnaire command', { timestamp: new Date().toISOString() }), entry('assistant', blocks)].join('\n') + '\n';
  writeFileSync(file, lines([{ type: 'thinking', thinking: '→ KIT-T009 filed (todo). Done.', signature }]));
  expect('allows when the receipt is in a narration block', run(d, { transcript_path: file }).code, 0);
  writeFileSync(file, lines([{ type: 'thinking', thinking: '→ KIT-T009 filed (todo). Done.', signature: 'c2ln' }]));
  expect('blocks when the same words sit in private thinking', run(d, { transcript_path: file }).code, 2);
}
// 3. request signal + [no-capture] dismissal -> ALLOW
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'we should eventually refactor this', 'Handled inline. [no-capture: done this turn]', new Date().toISOString());
  expect('allows on [no-capture]', run(d, { transcript_path: tx }).code, 0);
}
// 4. no request signal -> ALLOW
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'what does this function do?', 'It clamps the value.', new Date().toISOString());
  expect('allows non-request message', run(d, { transcript_path: tx }).code, 0);
}
// 5. signal but something captured to a store this turn -> ALLOW
{
  const d = makeRepo();
  writeFileSync(join(d, '.ai', 'inbox', '2026-06-03-1200-thing.md'), '(idea) something');
  const tx = writeTranscript(d, "I'd like X in the future", 'Logged it.', '2026-06-03T00:00:00.000Z');
  expect('allows when a store file was just written', run(d, { transcript_path: tx }).code, 0);
}
// 5b. the request routed with `t decide` / `t request` this turn is a capture (KIT-T808, KIT-T655)
for (const [store, file] of [['decisions', 'MAR-D013-overworld.md'], ['requests', 'MAR-R001-overworld.md']]) {
  const d = makeRepo();
  mkdirSync(join(d, '.ai', store), { recursive: true });
  writeFileSync(join(d, '.ai', store, file), '---\nid: x\n---\n');
  const tx = writeTranscript(d, 'Overworld would be nice if it has features like the other game', 'Recorded.', '2026-06-03T00:00:00.000Z');
  expect(`allows when ${store} got a file this turn`, run(d, { transcript_path: tx }).code, 0);
}
// 5c. a ticket edit alone never releases the valve
{
  const d = makeRepo();
  writeFileSync(join(d, '.ai', 'tickets', 'X-T001-a.md'), '---\nid: X-T001\n---\n');
  const tx = writeTranscript(d, "I'd like X in the future", 'Working.', '2026-06-03T00:00:00.000Z');
  expect('still blocks when only a ticket changed', run(d, { transcript_path: tx }).code, 2);
}
// 6. stop_hook_active -> ALLOW (loop-proof)
{
  const d = makeRepo();
  const tx = writeTranscript(d, "I'd like a new feature", 'no receipt here', new Date().toISOString());
  expect('allows when stop_hook_active (no loop)', run(d, { transcript_path: tx, stop_hook_active: true }).code, 0);
}
// 7. missing transcript -> ALLOW (fail-open)
{
  const d = makeRepo();
  expect('allows on missing transcript', run(d, { transcript_path: join(d, 'nope.jsonl') }).code, 0);
}
// 8. unadopted repo (no .ai) -> ALLOW
{
  const d = makeRepo({ adopt: false });
  const tx = writeTranscript(d, "I'd like a thing in the future", 'no receipt', new Date().toISOString());
  expect('no-ops on unadopted repo', run(d, { transcript_path: tx }).code, 0);
}

// 8b. Codex fallback: UserPromptSubmit snapshot works without parsing a transcript.
{
  const d = makeRepo();
  const stateDir = mkdtempSync(join(tmpdir(), 'rg-state-'));
  const env = { ...ISOLATED, CLAUDE_KIT_TURN_STATE: stateDir };
  capturePrompt(d, 'There needs to be a wider street', env);
  expect(
    'blocks from host-neutral prompt snapshot when transcript is unavailable',
    run(d, { last_assistant_message: 'I will handle that.' }, env).code,
    2,
  );
  expect(
    'snapshot fallback accepts a receipt from last_assistant_message',
    run(d, { last_assistant_message: '→ KIT-T901 captured.' }, env).code,
    0,
  );
}

// 9. blunt bug-report request (no polite phrasing) -> BLOCK
{
  const d = makeRepo();
  const tx = writeTranscript(d, "The moon shouldn't be a glowball on a clear day", 'Adjusted.', new Date().toISOString());
  expect('blocks a blunt bug-report ("shouldn\'t be")', run(d, { transcript_path: tx }).code, 2);
}
// 10. blunt "there needs to be" -> BLOCK
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'There needs to be a wider street', 'ok', new Date().toISOString());
  expect('blocks "there needs to be"', run(d, { transcript_path: tx }).code, 2);
}
// 11. "doesn't feel" + only a TICKET edited this turn (not inbox) -> BLOCK (valve is inbox-only)
{
  const d = makeRepo();
  writeFileSync(join(d, '.ai', 'tickets', 'HOD-T001-x.md'), '---\nid: HOD-T001\n---\nedited');
  const tx = writeTranscript(d, "200MPH doesn't feel like 200MPH", 'tuned the FOV', '2026-06-03T00:00:00.000Z');
  expect('a ticket edit does NOT release the valve', run(d, { transcript_path: tx }).code, 2);
}
// 12. plain question -> ALLOW (no over-match on the broadened signals)
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'how does the streaming ring work?', 'It loads chunks around the player.', new Date().toISOString());
  expect('allows a plain how/what question', run(d, { transcript_path: tx }).code, 0);
}

// 13. a harness task-notification (request-shaped) is NOT a user request -> ALLOW
{
  const d = makeRepo();
  const note = '<task-notification>\n<task-id>abc</task-id>\nresult: the thing does not work and we should fix it.\n</task-notification>';
  const tx = writeTranscript(d, note, 'Reviewed and committed.', new Date().toISOString());
  expect('ignores a task-notification as a request', run(d, { transcript_path: tx }).code, 0);
}
// 14. a real request is still caught when a task-notification arrives AFTER it
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
    JSON.stringify({ type: 'user', message: { role: 'user', content: '<task-notification>\n<task-id>z</task-id>\nresult: should look fine now\n</task-notification>' }, timestamp: new Date().toISOString() }),
  ].join('\n') + '\n');
  expect('still blocks the real request behind a later notification', run(d, { transcript_path: file }).code, 2);
}

// 14b. a subagent hand-back (request-shaped, harness-injected) is NOT a user request -> ALLOW
{
  const handBack = '<agent-message from="a04fab6619902ed75">\n[Subagent hand-back] The text below is the final report of a subagent.\nThere needs to be a wider street and we should fix the gate.\n</agent-message>';
  const bare = '[Subagent hand-back] The text below is the final report of a subagent. We should fix the gate.';
  const d = makeRepo();
  expect('ignores an agent-message hand-back as a request', run(d, { transcript_path: writeTranscript(d, handBack, 'Relayed.', new Date().toISOString()) }).code, 0);
  const d2 = makeRepo();
  expect('ignores a bare hand-back frame as a request', run(d2, { transcript_path: writeTranscript(d2, bare, 'Relayed.', new Date().toISOString()) }).code, 0);
}
// 14c. a genuine prompt AFTER a hand-back is still caught when nothing captured it
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  const handBack = '<agent-message from="a04fab6619902ed75">\n[Subagent hand-back] The text below is the final report of a subagent.\nDone.\n</agent-message>';
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: handBack }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Relayed.' }] } }),
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
  ].join('\n') + '\n');
  expect('still blocks a genuine prompt after a hand-back', run(d, { transcript_path: file }).code, 2);
}

// 14d. real shape: a compaction summary, then a peer hand-back (isMeta) whose UserPromptSubmit
// snapshot holds the bare `<agent-message` text -> the snapshot fallback must not nudge on it
{
  const d = makeRepo();
  const stateDir = mkdtempSync(join(tmpdir(), 'rg-state-'));
  const env = { ...ISOLATED, CLAUDE_KIT_TURN_STATE: stateDir };
  const body = '<agent-message from="ae81eec5ba046208c">\n[Subagent hand-back] The text below is the final report of a subagent this session delegated to.\n  There needs to be a wider street and we should fix the gate.\n</agent-message>';
  const file = join(d, 'transcript.jsonl');
  const ts = new Date().toISOString();
  writeFileSync(file, [
    JSON.stringify({ type: 'user', isCompactSummary: true, message: { role: 'user', content: 'This session is being continued from a previous conversation that ran out of context. Summary follows.' }, timestamp: ts }),
    JSON.stringify({ type: 'user', isMeta: true, origin: { kind: 'peer', handback: true }, message: { role: 'user', content: `Another Claude session sent a message:\n${body}\n\nThat "other Claude session" is an agent working inside this same session.` }, timestamp: ts }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Relayed.' }] } }),
  ].join('\n') + '\n');
  capturePrompt(d, body, env);
  expect('ignores a hand-back snapshot after a compaction summary', run(d, { transcript_path: file }, env).code, 0);
  const d2 = makeRepo();
  capturePrompt(d2, body, env);
  expect('ignores a hand-back snapshot when the transcript is unavailable', run(d2, { last_assistant_message: 'Relayed.' }, env).code, 0);
}

// 15. a skill/slash-command prompt (isMeta:true, request-shaped) is NOT a user request -> ALLOW
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  writeFileSync(file, [
    JSON.stringify({ type: 'user', isMeta: true, sourceToolUseID: 'toolu_x',
      message: { role: 'user', content: [{ type: 'text', text: 'Classify and route the following per the contract. We should add a wider street.' }] },
      timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Routed it.' }] } }),
  ].join('\n') + '\n');
  expect('ignores a skill prompt (isMeta) as a request', run(d, { transcript_path: file }).code, 0);
}
// 16. a real request is still caught when an isMeta skill prompt arrives AFTER it
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
    JSON.stringify({ type: 'user', isMeta: true, sourceToolUseID: 'toolu_y',
      message: { role: 'user', content: [{ type: 'text', text: 'Read-only standup. Run the survey and show it.' }] },
      timestamp: new Date().toISOString() }),
  ].join('\n') + '\n');
  expect('still blocks the real request behind a later skill prompt', run(d, { transcript_path: file }).code, 2);
}

// 17. a harness COMPACTION summary (isCompactSummary, request-shaped) is NOT a request -> ALLOW
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  const summary = 'This session is being continued from a previous conversation that ran out of '
    + 'context. The summary below covers the earlier portion. We should add a wider street and '
    + 'fix the moon. There needs to be a command for that.';
  writeFileSync(file, [
    JSON.stringify({ type: 'user', isCompactSummary: true, isVisibleInTranscriptOnly: true,
      message: { role: 'user', content: summary }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Resuming the work.' }] } }),
  ].join('\n') + '\n');
  expect('ignores a compaction summary as a request', run(d, { transcript_path: file }).code, 0);
}
// 18. the SAME, but the structural flag is absent — the preamble fail-safe still catches it -> ALLOW
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  const summary = 'This session is being continued from a previous conversation that ran out of '
    + 'context. We should add a wider street.';
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: summary }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
  ].join('\n') + '\n');
  expect('preamble fail-safe catches an unflagged summary', run(d, { transcript_path: file }).code, 0);
}
// 19. a genuine request typed AFTER the resume is STILL flagged (filter is scoped to the summary,
//     not the resumed turn — criterion 2) -> BLOCK
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  const summary = 'This session is being continued from a previous conversation that ran out of context.';
  writeFileSync(file, [
    JSON.stringify({ type: 'user', isCompactSummary: true, message: { role: 'user', content: summary }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Resumed.' }] } }),
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
  ].join('\n') + '\n');
  expect('still blocks a real request typed after the resume', run(d, { transcript_path: file }).code, 2);
}
// 20. a pre-compaction request BEFORE the summary is NOT resurrected (the summary is the turn
//     boundary; that request was already handled in its own turn) -> ALLOW
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  const summary = 'This session is being continued from a previous conversation that ran out of context.';
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: '2026-01-01T00:00:00.000Z' }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Done, → KIT-T999 filed.' }] } }),
    JSON.stringify({ type: 'user', isCompactSummary: true, message: { role: 'user', content: summary }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Resumed.' }] } }),
  ].join('\n') + '\n');
  expect('does not resurrect a pre-compaction request', run(d, { transcript_path: file }).code, 0);
}


// 21. a [no-capture] in an EARLIER reply of the same prompt clears later Stops (hand-back turn) -> ALLOW
{
  const d = makeRepo();
  const file = join(d, 'transcript.jsonl');
  writeFileSync(file, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Routed. [no-capture: already in tickets]' }] } }),
    JSON.stringify({ type: 'user', isMeta: true, message: { role: 'user', content: 'Stop hook feedback: please capture' }, timestamp: new Date().toISOString() }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Agent finished; here is the result.' }] } }),
  ].join('\n') + '\n');
  expect('earlier-reply token clears the prompt', run(d, { transcript_path: file }).code, 0);
}
// 22. fires at most once per prompt: a second Stop for the same prompt is allowed
{
  const d = makeRepo();
  const tx = writeTranscript(d, 'There needs to be a wider street', 'ok', new Date().toISOString());
  const first = run(d, { transcript_path: tx }).code;
  expect('first Stop blocks', first, 2);
  expect('second Stop for the same prompt allows', run(d, { transcript_path: tx }).code, 0);
}


// 23. routing out of the session repo: the kit store and a store NAMED in the turn count; an
//     arbitrary registered project does not (session scope = repo + submodules + kit + named)
{
  const mkStore = () => { const dir = mkdtempSync(join(tmpdir(), 'rg-other-')); mkdirSync(join(dir, '.ai', 'tickets'), { recursive: true }); return dir; };
  const kit = mkStore();
  const stranger = mkStore();
  const named = mkStore();
  const regFile = join(mkdtempSync(join(tmpdir(), 'rg-reg2-')), 'registry.json');
  writeFileSync(regFile, JSON.stringify({ projects: { 'claude-kit': kit, stranger, named } }));
  const env = { ...process.env, CLAUDE_KIT_REGISTRY: regFile };
  const turn = (commands = []) => {
    const d = makeRepo();
    const file = join(d, 'transcript.jsonl');
    const rows = [JSON.stringify({ type: 'user', message: { role: 'user', content: 'There needs to be a wider street' }, timestamp: '2026-06-03T00:00:00.000Z' })];
    for (const command of commands) rows.push(JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'tool_use', name: 'Bash', input: { command } }] } }));
    rows.push(JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }));
    writeFileSync(file, rows.join('\n') + '\n');
    return { d, file };
  };
  const a = turn();
  expect('blocks while no scoped store changed', run(a.d, { transcript_path: a.file }, env).code, 2);
  writeFileSync(join(stranger, '.ai', 'tickets', 'ZZ-T1-x.md'), '---\nid: ZZ-T1\n---\n');
  const b = turn();
  expect('an arbitrary registered project does not count', run(b.d, { transcript_path: b.file }, env).code, 2);
  writeFileSync(join(named, '.ai', 'tickets', 'NN-T1-x.md'), '---\nid: NN-T1\n---\n');
  const c = turn(['node cap.mjs --project named bug "x"']);
  expect('a store named with --project in the turn counts', run(c.d, { transcript_path: c.file }, env).code, 0);
  writeFileSync(join(kit, '.ai', 'tickets', 'KIT-T900-x.md'), '---\nid: KIT-T900\n---\n');
  const e = turn();
  expect('the claude-kit store always counts', run(e.d, { transcript_path: e.file }, env).code, 0);
}
// 24. storytelling and design description are not requests, on the built-in signals and on a project's own list
//     that carries the time phrases (road-generator's capture.signals); a time phrase in an ask still blocks
{
  const STORY = "So it's alien technology. An acient race of aliens seeds organic life on planets because it must consume organic life, but there was a kink in the plan at some point. Yadda yadda, almost everyone disappeared and very little of humanity remains.";
  const PROJECT_SIGNALS = ["we should", "in the future", "eventually", "at some point", "down the (road|line)"];
  const withSignals = () => {
    const d = makeRepo();
    writeFileSync(join(d, '.ai', 'config.yml'), `capture:\n  enabled: true\n  mode: block-once\n  signals:\n${PROJECT_SIGNALS.map((s) => `    - "${s}"`).join('\n')}\n`);
    return d;
  };
  const verdict = (d, text) => run(d, { transcript_path: writeTranscript(d, text, 'ok', new Date().toISOString()) }).code;
  expect('the alien design story is not a request (built-in signals)', verdict(makeRepo(), STORY), 0);
  expect('the alien design story is not a request (a project list with "at some point")', verdict(withSignals(), STORY), 0);
  expect('a past-tense "eventually" in a story is not a request', verdict(withSignals(), 'Eventually the colony ship ran dry and the crew scattered.'), 0);
  expect('a second-person story line is not a request', verdict(withSignals(), 'Eventually you find the wreck of the seed ship.'), 0);
  expect('"at some point we should add X" still blocks (project list)', verdict(withSignals(), 'At some point we should add a minimap.'), 2);
  expect('"eventually you could add X" still blocks on a time phrase alone', verdict(withSignals(), 'Eventually you could add rain to the tropics.'), 2);
  expect('"down the road the city needs X" still blocks', verdict(withSignals(), 'Down the road the city needs a subway.'), 2);
  expect('"at some point we should add X" still blocks (built-in signals)', verdict(makeRepo(), 'At some point we should add a minimap.'), 2);
}
// 25. a peer session's message and every harness frame are never a request, however the frame arrives (KIT-T2062, KIT-T1767)
{
  const ASK = 'There needs to be a wider street';
  const frames = {
    'a cross-session-message': `<cross-session-message from="claude-kit-ad">\n${ASK}\n</cross-session-message>`,
    'a cross-session-message with its attributes on several lines': `<cross-session-message\n  from="claude-kit-ad"\n  sent="now"\n>\n${ASK}\n</cross-session-message>`,
    'a cross-session-message with leading text': `Another Claude session sent a message while you were working:\n<cross-session-message from="claude-kit-ad">\n${ASK}\n</cross-session-message>`,
    'a cross-session-message with no closing tag': `<cross-session-message from="claude-kit-ad">\n${ASK}`,
    'a cross-session-message inside a system-reminder': `<system-reminder>\n<cross-session-message from="claude-kit-ad">\n${ASK}\n</cross-session-message>\n</system-reminder>`,
    'a cross-session-message inside a task-notification': `<task-notification>\n<cross-session-message from="claude-kit-ad">\n${ASK}\n</cross-session-message>\n</task-notification>`,
    'an agent-message with leading text': `Another Claude session sent a message:\n<agent-message from="a04fab6619902ed75">\n${ASK}\n</agent-message>`,
    'a teammate-message': `<teammate-message teammate_id="lead">\n${ASK}\n</teammate-message>`,
    'a channel message': `<channel source="chat">\n${ASK}\n</channel>`,
    'a hand-back frame after leading text': `Relay this.\n[Subagent hand-back] The text below is the final report of a subagent.\n${ASK}`,
  };
  for (const [name, text] of Object.entries(frames)) {
    const d = makeRepo();
    expect(`ignores ${name} as a request`, run(d, { transcript_path: writeTranscript(d, text, 'Relayed.', new Date().toISOString()) }).code, 0);
  }
  {
    const d = makeRepo();
    const file = join(d, 'transcript.jsonl');
    writeFileSync(file, `${JSON.stringify({ type: 'user', message: { role: 'user', content: [{ type: 'text', text: `<cross-session-message from="x">\n${ASK}\n</cross-session-message>` }] }, timestamp: new Date().toISOString() })}\n${JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Relayed.' }] } })}\n`);
    expect('ignores a peer message delivered as a text block', run(d, { transcript_path: file }).code, 0);
  }
  {
    const d = makeRepo();
    const file = join(d, 'transcript.jsonl');
    writeFileSync(file, `${JSON.stringify({ type: 'user', origin: { kind: 'peer' }, message: { role: 'user', content: ASK }, timestamp: new Date().toISOString() })}\n${JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Relayed.' }] } })}\n`);
    expect('ignores an entry whose origin is a peer, whatever its text', run(d, { transcript_path: file }).code, 0);
  }
  {
    const d = makeRepo();
    const env = { ...ISOLATED, CLAUDE_KIT_TURN_STATE: mkdtempSync(join(tmpdir(), 'rg-state-')) };
    capturePrompt(d, `<cross-session-message from="claude-kit-ad">\n${ASK}\n</cross-session-message>`, env);
    expect('ignores a peer message held only as the prompt snapshot', run(d, { last_assistant_message: 'Relayed.' }, env).code, 0);
  }
  {
    const d = makeRepo();
    const file = join(d, 'transcript.jsonl');
    writeFileSync(file, [
      JSON.stringify({ type: 'user', message: { role: 'user', content: ASK }, timestamp: new Date().toISOString() }),
      JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'ok' }] } }),
      JSON.stringify({ type: 'user', message: { role: 'user', content: `<cross-session-message from="claude-kit-ad">\nstatus: done\n</cross-session-message>` }, timestamp: new Date().toISOString() }),
      JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'Relayed.' }] } }),
    ].join('\n') + '\n');
    expect('still blocks the real request behind a later peer message', run(d, { transcript_path: file }).code, 2);
  }
  {
    const d = makeRepo();
    expect('still blocks a real request that only names the frame in words', run(d, { transcript_path: writeTranscript(d, `${ASK}, like the cross-session message did`, 'ok', new Date().toISOString()) }).code, 2);
  }
}

console.log(failures ? `\n${failures} FAILED` : '\nALL PASS');
process.exit(failures ? 1 : 0);
