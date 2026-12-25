// asked (KIT-T1821): the questions the maintainer writes are recorded with his exact words, an answer is attached later, a Stop
// check blocks an unanswered one once, and one local page lists them. Agent reports, task notices and hook text are never his
// questions. Run: node hooks/asked.test.mjs

import { spawnSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { ENV, SCRIPTS, adopted, cleanup, hook, reporter, script, tmpDir } from './test-harness.mjs';
import { questionsIn } from './legacy/lib/asked-detect.mjs';
import { captureMessages, humanMessages } from './legacy/lib/asked-scan.mjs';
import { addQuestion, answerQuestion, askedDir, dismissQuestion, markSeen, markTold, openFor, questionCounts, readState, recordStatus, setProject, summaryLine, unannounced } from './lib/asked-store.mjs';
import { answersLine } from './lib/asked-notice.mjs';
import { notifyAnswered } from './lib/asked-notify.mjs';
import { writeConfig } from './lib/asked-store.mjs';
import { pagePath, questionsUrl, writePage } from './lib/asked-page.mjs';
import { webDir } from './lib/web-ui.mjs';

process.env.CLAUDE_KIT_REGISTRY = ENV.CLAUDE_KIT_REGISTRY;
const { ok, done } = reporter('asked');
const RUN = `${process.pid}-${Date.now()}`;
const home = ENV.CLAUDE_HOME;
const storeDir = askedDir(home);

const OLD_FILES = 'There are a lot of old files in D:\\dev\\road-generator\\target. Do we need them all?';
const GAUNTLET = "Have you been having gauntlet loop critiques of the interiors of these houses? They're very flat with shit lighting. No furniture. I've seen glitchy geometry on windows.";
const FLATLAND = "I also don't see these in context to an enviornment. Are these running in a flatland vacuum?";
const NOTICE = '<task-notification>\n<task-id>ab97ed429660a94c5</task-id>\n<status>completed</status>\n<summary>Agent "Critic: house room layouts" completed. Why does the mesher drop the east bend?</summary>\n</task-notification>';
const PEER = '<agent-message from="a966d9733e1aad33c">\n[Subagent hand-back] The text below is the final report of a subagent. Do we need the second lane? I do not know why the census fails.\n</agent-message>';

const stamp = (n) => new Date(Date.UTC(2026, 11, 8, 4, 0, n)).toISOString();
const userEntry = (text, n = 0) => ({ type: 'user', timestamp: stamp(n), message: { role: 'user', content: text } });
const queued = (prompt, kind = 'human', n = 0) => ({ type: 'attachment', timestamp: stamp(n), attachment: { type: 'queued_command', prompt, origin: { kind }, timestamp: stamp(n) } });
const toolResult = (n = 0) => ({ type: 'user', timestamp: stamp(n), message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 't1', content: 'Why is this red? Do we need it?' }] } });
const lines = (...entries) => `${entries.map((e) => JSON.stringify(e)).join('\n')}\n`;

try {
  ok('detector: a question mark ends a question; only the question sentence is taken from a longer message', questionsIn(OLD_FILES).join('|') === 'Do we need them all?' && questionsIn(GAUNTLET).join('|') === 'Have you been having gauntlet loop critiques of the interiors of these houses?' && questionsIn(FLATLAND).join('|') === 'Are these running in a flatland vacuum?');
  ok('detector: several questions in one message are several questions', questionsIn('Why is the lane narrow? And who owns the east bend? Push it.').length === 2);
  ok('detector: a question without a question mark (I don\'t know why, why does, tell me why)', questionsIn("I don't know why the lanes are so narrow.").length === 1 && questionsIn('why does the mesher drop the east bend').length === 1 && questionsIn('Explain why the census fails.').length === 1 && questionsIn('Not sure how the cache keys work').length === 1);
  for (const [name, text] of [['an order', 'Run the census and push.'], ['a statement', 'What I changed is the cache.'], ['a fenced block', 'Output:\n```\nwhy is it red?\n```\nDone.'], ['a quoted question', 'He said "why is it red?" to me.'], ['a blockquote', '> Do we need it?\n\nLanded.'], ['a polite request', 'Can you push it?'], ['an exclamation', 'What a mess!'], ['empty', '']]) {
    ok(`detector: ${name} is no question`, questionsIn(text).length === 0);
  }
  ok('detector: a polite request that asks to know is a question', questionsIn('Can you explain why the lane is narrow?').length === 1);

  const mixed = [userEntry(OLD_FILES, 1), toolResult(2), userEntry(NOTICE, 3), queued(FLATLAND, 'human', 4), queued(NOTICE, 'task-notification', 5), queued(PEER, 'peer', 6), userEntry(PEER, 7), { ...userEntry('Why is this meta?'), isMeta: true }, userEntry('Stop hook feedback: Why is it blocked?', 8), userEntry('<system-reminder>Do we need this?</system-reminder>', 9)];
  const wrote = humanMessages(mixed);
  ok('scan: only what the maintainer wrote counts: his prompt and his queued message; tool results, task notices, agent reports, meta entries and hook text never', wrote.map((m) => m.text).join('|') === `${OLD_FILES}|${FLATLAND}`);
  const sink = tmpDir('asked-store-');
  ok('scan: the notices and the agent report produce no question at all', captureMessages(sink, { project: 'p', session: 's', messages: humanMessages([userEntry(NOTICE), queued(NOTICE, 'task-notification'), queued(PEER, 'peer'), userEntry(PEER)]) }).length === 0 && readState(sink).records.length === 0);

  const a = addQuestion(sink, { project: 'road-generator', session: 's1', words: OLD_FILES.slice(-20), message: OLD_FILES, at: '2026-12-08T03:45:59.383Z' });
  ok('store: a record keeps his words, the time, the project and the session, and starts open', a && a.words === OLD_FILES.slice(-20) && a.asked === '2026-12-08T03:45:59.383Z' && a.project === 'road-generator' && a.session === 's1' && recordStatus(a) === 'open');
  ok('store: the same words from the same session are one record', addQuestion(sink, { project: 'road-generator', session: 's1', words: `  ${OLD_FILES.slice(-20).toUpperCase()}  `, message: 'x' }) === null && readState(sink).records.length === 1);
  const b = addQuestion(sink, { project: 'groovegrid', session: 's2', words: 'Why is the kit slow?', message: 'Why is the kit slow?', at: '2026-12-08T04:00:00.000Z' });
  ok('store: the same words from another session are their own record', b && readState(sink).records.length === 2);
  answerQuestion(sink, a.id, { text: 'No; about 12 GB can go.', session: 's1', at: '2026-12-08T05:00:00.000Z' });
  const afterOne = readState(sink).records.find((r) => r.id === a.id);
  ok('store: an answer is attached to the same record', afterOne.answers.length === 1 && afterOne.answers[0].text === 'No; about 12 GB can go.' && recordStatus(afterOne) === 'answered');
  answerQuestion(sink, a.id.slice(0, 9), { text: 'Changed: nothing is deleted yet.', at: '2026-12-08T06:00:00.000Z' });
  const afterTwo = readState(sink).records.find((r) => r.id === a.id);
  ok('store: a changed answer is added to the record, the first stays, and an id prefix is enough', afterTwo.answers.length === 2 && afterTwo.answers[0].text === 'No; about 12 GB can go.' && afterTwo.answers[1].text.startsWith('Changed'));
  ok('store: an empty answer and an over-long answer are refused', (() => { try { answerQuestion(sink, a.id, { text: '  ' }); return false; } catch { /* expected */ } try { answerQuestion(sink, a.id, { text: 'x'.repeat(2000) }); return false; } catch { return true; } })());
  ok('store: an unknown id is refused', (() => { try { answerQuestion(sink, 'qa-nope', { text: 'x' }); return false; } catch (e) { return /no question/.test(e.message); } })());
  const { records } = readState(sink);
  ok('store: open questions come first, then answered ones newest first', records[0].id === b.id && records[1].id === a.id);
  dismissQuestion(sink, b.id, { reason: 'a statement', at: '2026-12-08T07:00:00.000Z' });
  ok('store: a dismissed sentence is no longer open and sorts last', recordStatus(readState(sink).records.at(-1)) === 'dismissed' && openFor(sink, 's2').length === 0);
  const NOW = Date.parse('2026-12-08T08:00:00.000Z');
  ok('summary: an unseen answer is counted, then cleared by seen', summaryLine(sink).includes('1 answer to your questions not yet seen') && (markSeen(sink, '2026-12-08T07:30:00.000Z'), summaryLine(sink) === ''));
  const open = addQuestion(sink, { project: 'p', session: 's3', words: 'Where is it?', message: 'Where is it?', at: '2026-12-08T07:40:00.000Z' });
  ok('summary: an open question is counted and the line names the page, or the address it is given', summaryLine(sink).includes('1 question still unanswered') && summaryLine(sink).includes(pagePath(sink)) && summaryLine(sink, 'http://127.0.0.1:4319/questions').endsWith('open http://127.0.0.1:4319/questions') && open);
  ok('summary: an answer of any age stays unseen until seen is recorded after it', (() => { const quiet = tmpDir('asked-old-'); const r = addQuestion(quiet, { project: 'p', session: 's', words: 'Why?', message: 'Why?', at: '2026-12-01T00:00:00.000Z' }); answerQuestion(quiet, r.id, { text: 'Because.', at: '2026-12-01T00:01:00.000Z' }); const before = questionCounts(quiet); markSeen(quiet, '2026-12-01T00:02:00.000Z'); return before.unseen === 1 && questionCounts(quiet).unseen === 0; })());
  const told = tmpDir('asked-told-');
  const live = addQuestion(told, { project: 'p', session: 's9', words: 'Why is it slow?', message: 'Why is it slow?', at: '2026-12-08T07:00:00.000Z' });
  const old = addQuestion(told, { project: 'p', session: 's9', words: 'Why was it slow last week?', message: 'x', at: '2026-11-20T07:00:00.000Z' });
  const backfilled = addQuestion(told, { project: 'p', session: 'backfill', words: 'Was it answered in the chat?', message: 'x', at: '2026-12-08T07:01:00.000Z', source: 'backfill' });
  answerQuestion(told, live.id, { text: 'The cache was cold.', at: '2026-12-08T07:30:00.000Z' });
  answerQuestion(told, old.id, { text: 'Same cause.', at: '2026-11-20T07:30:00.000Z' });
  answerQuestion(told, backfilled.id, { text: 'Yes.', at: '2026-12-08T07:31:00.000Z' });
  const asker = { session: 's9', project: 'p', now: NOW };
  ok('announce: only a live answer inside the window is announced; a backfilled or old one is not', unannounced(told, asker).map((r) => r.id).join() === live.id);
  markTold(told, [live.id], { at: '2026-12-08T07:50:00.000Z' });
  ok('announce: a told answer is not announced again, a newer answer to it is', unannounced(told, asker).length === 0 && (answerQuestion(told, live.id, { text: 'Fixed since.', at: '2026-12-08T07:55:00.000Z' }), unannounced(told, asker).length === 1));
  const line = answersLine(unannounced(told, asker), 'http://127.0.0.1:4319/questions');
  ok('announce: the reply line carries the question, its project, the newest answer and the address', line.startsWith('Answers since your last message: "Why is it slow?" (p): Fixed since.') && line.endsWith('All answers: http://127.0.0.1:4319/questions'));
  ok('project: a record is refiled by an event and the log keeps the original', setProject(told, live.id, 'road-generator').project === 'road-generator' && readFileSync(join(told, 'events.jsonl'), 'utf8').includes('"project":"p"'));

  const pageDir = tmpDir('asked-page-');
  const evil = addQuestion(pageDir, { project: 'p', session: 's', words: 'Why does </script><b>x</b> break?', message: 'Why does </script><b>x</b> break?' });
  answerQuestion(pageDir, evil.id, { text: 'It does not.' });
  const pagePathWritten = writePage(pageDir);
  const dataJs = readFileSync(join(pageDir, 'data.js'), 'utf8');
  const shell = readFileSync(pagePathWritten, 'utf8');
  const forwardTo = questionsUrl(pageDir);
  ok('page: one fixed path, and the old page and its data file forward to the web UI Questions section', pagePathWritten === join(pageDir, 'index.html') && /^http:\/\/127\.0\.0\.1:\d+\/questions$/.test(forwardTo) && shell.includes(`url=${forwardTo}`) && dataJs.includes(`location.replace("${forwardTo}")`));
  ok('page: the forwarder holds no question text, so a question cannot inject markup into it', !shell.includes('</script><b>') && !dataJs.includes('</script><b>') && !shell.includes('Why does'));

  const repoDir = adopted(false);
  const project = basename(repoDir);
  const transcript = join(tmpDir('asked-tr-'), 'session.jsonl');
  const sid = `prompt-${RUN}`;
  const prompt = (text, extra = {}) => hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: sid, cwd: repoDir, transcript_path: transcript, prompt: text, ...extra }, repoDir);
  writeFileSync(transcript, lines(userEntry('earlier work', 0)));
  const first = prompt(OLD_FILES);
  const recorded = readState(storeDir).records.filter((r) => r.session === sid);
  ok('capture: a prompt with a question records his exact words, the project and the session, open', recorded.length === 1 && recorded[0].words === 'Do we need them all?' && recorded[0].message === OLD_FILES && recorded[0].project === project && recordStatus(recorded[0]) === 'open' && Math.abs(Date.parse(recorded[0].asked) - Date.now()) < 60000);
  const context = (r) => { try { return JSON.parse(r.out).hookSpecificOutput.additionalContext; } catch { return ''; } };
  ok('capture: the hook tells the session the exact command that attaches the answer', first.code === 0 && context(first).includes(`asked answer ${recorded[0].id} "`) && context(first).includes('Do we need them all?'));
  ok('capture: the forwarding page exists after a capture', existsSync(join(storeDir, 'index.html')) && readFileSync(join(storeDir, 'data.js'), 'utf8').includes('/questions'));
  prompt(OLD_FILES);
  ok('capture: the same prompt twice is one record', readState(storeDir).records.filter((r) => r.session === sid).length === 1);
  prompt(`${FLATLAND} Also: I don't know why the lanes are so narrow. Push it.`);
  ok('capture: two questions in one prompt are two records, one without a question mark', readState(storeDir).records.filter((r) => r.session === sid).length === 3);
  const before = readState(storeDir).records.length;
  const quiet = [prompt(NOTICE), prompt(PEER), prompt('Push it and tell me the sha.'), prompt('Why is it red?', { agent_id: 'abc123' }), hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: sid, cwd: repoDir, prompt: 'Why?', transcript_path: join(tmpDir('x-'), 'subagents', 'agent-abc.jsonl') }, repoDir)];
  ok('capture: a task notice, an agent report, an order and a subagent record nothing and print nothing', readState(storeDir).records.length === before && quiet.every((r) => r.code === 0 && r.out.trim() === ''));

  appendFileSync(transcript, lines(queued('And is the second lane wired? Say what you see.', 'human', 10), queued(NOTICE, 'task-notification', 11), queued(PEER, 'peer', 12)));
  const mid = hook('asked-capture.mjs', { hook_event_name: 'PostToolUse', session_id: sid, cwd: repoDir, transcript_path: transcript, tool_name: 'Bash' }, repoDir);
  const midRecords = readState(storeDir).records.filter((r) => r.session === sid && r.words.startsWith('And is the second lane'));
  ok('capture: a message typed while a turn runs is recorded from the transcript at the next tool call, and the notices beside it are not',midRecords.length === 1 && midRecords[0].source === 'transcript' && context(mid).includes('asked answer') && readState(storeDir).records.filter((r) => r.session === sid).length === 4);
  appendFileSync(transcript, lines(userEntry('And is the second lane wired? Say what you see.', 13)));
  hook('asked-capture.mjs', { hook_event_name: 'PostToolUse', session_id: sid, cwd: repoDir, transcript_path: transcript }, repoDir);
  ok('capture: the same message again as a user entry is no second record', readState(storeDir).records.filter((r) => r.session === sid).length === 4);

  const web = webDir(home);
  mkdirSync(web, { recursive: true });
  const noLease = prompt('Push it, then tell me the sha.');
  ok('address: with no live web UI the prompt says nothing about it', context(noLease) === '' && !existsSync(join(web, 'address-told')));
  writeFileSync(join(web, 'server.json'), JSON.stringify({ pid: process.pid, port: 4399, root: 'x', startedAt: new Date().toISOString() }));
  const withAddress = prompt('Push it again, then tell me the sha.');
  ok('address: with the web UI up, the first prompt asks the reply to tell Chris the address, once', context(withAddress).includes('http://127.0.0.1:4399/questions') && existsSync(join(web, 'address-told')));
  ok('address: the next prompt does not repeat it', context(prompt('Push it a third time, then tell me the sha.')) === '');
  rmSync(join(web, 'server.json'));
  rmSync(join(web, 'address-told'));

  const gsid = `gate-${RUN}`;
  const gtranscript = join(tmpDir('asked-gate-'), 'session.jsonl');
  const gate = (extra = {}) => hook('asked-gate.mjs', { hook_event_name: 'Stop', session_id: gsid, cwd: repoDir, transcript_path: gtranscript, ...extra }, repoDir);
  writeFileSync(gtranscript, lines(userEntry('earlier', 0)));
  hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: gsid, cwd: repoDir, transcript_path: gtranscript, prompt: 'Why is the mesher slow?' }, repoDir);
  const blocked = gate();
  const gateRecord = openFor(storeDir, gsid)[0];
  ok('gate: a question with no answer at the end of the turn blocks once, with his words and the exact command', blocked.code === 2 && blocked.out.includes('Why is the mesher slow?') && blocked.out.includes(`asked answer ${gateRecord.id} "`) && blocked.out.includes(`asked dismiss ${gateRecord.id}`) && blocked.out.includes('id: asked-answer'));
  ok('gate: the same unanswered question does not block a second time', gate().code === 0);
  ok('gate: a stop_hook_active stop and a subagent stop pass', gate({ stop_hook_active: true }).code === 0 && gate({ agent_id: 'abc123' }).code === 0);
  const rsid = `gate-answered-${RUN}`;
  const rtranscript = join(tmpDir('asked-gate-'), 'session.jsonl');
  writeFileSync(rtranscript, lines(userEntry('earlier', 0)));
  hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: rsid, cwd: repoDir, transcript_path: rtranscript, prompt: 'Why is the cache cold?' }, repoDir);
  const rec = openFor(storeDir, rsid)[0];
  const run = script('asked.mjs', ['answer', rec.id, 'The', 'cache', 'key', 'changed.'], repoDir);
  ok('gate: an answered question passes', run.code === 0 && hook('asked-gate.mjs', { hook_event_name: 'Stop', session_id: rsid, cwd: repoDir, transcript_path: rtranscript }, repoDir).code === 0);
  const dsid = `gate-dismissed-${RUN}`;
  const dtranscript = join(tmpDir('asked-gate-'), 'session.jsonl');
  writeFileSync(dtranscript, lines(userEntry('earlier', 0)));
  hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: dsid, cwd: repoDir, transcript_path: dtranscript, prompt: "I don't know why you keep saying that." }, repoDir);
  script('asked.mjs', ['dismiss', openFor(storeDir, dsid)[0].id, 'a', 'complaint,', 'not', 'a', 'question'], repoDir);
  ok('gate: a sentence dismissed as not a question passes', hook('asked-gate.mjs', { hook_event_name: 'Stop', session_id: dsid, cwd: repoDir, transcript_path: dtranscript }, repoDir).code === 0);
  const msid = `gate-mid-${RUN}`;
  const mtranscript = join(tmpDir('asked-gate-'), 'session.jsonl');
  writeFileSync(mtranscript, lines(userEntry('earlier', 0)));
  hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: msid, cwd: repoDir, transcript_path: mtranscript, prompt: 'Start the census.' }, repoDir);
  appendFileSync(mtranscript, lines(queued('Where does the census write?', 'human', 20)));
  const midGate = hook('asked-gate.mjs', { hook_event_name: 'Stop', session_id: msid, cwd: repoDir, transcript_path: mtranscript }, repoDir);
  ok('gate: a question typed during the turn is recorded by the stop check itself and blocks once', midGate.code === 2 && midGate.out.includes('Where does the census write?'));
  ok('gate: a session with no question passes', hook('asked-gate.mjs', { hook_event_name: 'Stop', session_id: `none-${RUN}`, cwd: repoDir, transcript_path: gtranscript }, repoDir).code === 0);

  const cliDir = adopted(false);
  const cliHome = tmpDir('asked-cli-home-');
  const cli = (args) => script('asked.mjs', args, cliDir, { CLAUDE_HOME: cliHome });
  const added = cli(['add', '--project', 'road-generator', '--at', '2026-12-08T04:17:30.537Z', '--words', 'Are these running in a flatland vacuum?', '--message', FLATLAND, '--answer', 'Yes, a test street of 16 houses on a flat field; the real town comes next.', '--answered-at', '2026-12-08T04:30:00.000Z']);
  const cliState = readState(askedDir(cliHome));
  ok('cli add: a record is made by hand with its own times and answer (backfill)', added.code === 0 && cliState.records.length === 1 && cliState.records[0].asked === '2026-12-08T04:17:30.537Z' && cliState.records[0].answers[0].at === '2026-12-08T04:30:00.000Z' && cliState.records[0].session === 'backfill');
  ok('cli add: the same record twice is refused quietly', cli(['add', '--project', 'road-generator', '--words', 'Are these running in a flatland vacuum?']).out.includes('already'));
  const id = cliState.records[0].id;
  ok('cli answer: a second answer is added to the record', cli(['answer', id, 'Correction:', 'ten', 'houses.']).code === 0 && readState(askedDir(cliHome)).records[0].answers.length === 2 && readState(askedDir(cliHome)).records[0].answers[1].text === 'Correction: ten houses.');
  ok('cli list: open questions only unless --all', cli(['list']).out.includes('no open questions') && cli(['list', '--all']).out.includes('flatland'));
  ok('cli answer: an unknown id exits 1 with a plain message', (() => { const r = cli(['answer', 'qa-none', 'x']); return r.code === 1 && /no question/.test(r.err); })());
  ok('cli notify: off by default, on and off by command', cli(['notify', 'status']).out.includes('off') && cli(['notify', 'on']).out.includes('on') && cli(['notify', 'off']).out.includes('off'));
  ok('cli seen and page: seen records the time, page prints the web UI address', cli(['seen']).code === 0 && cli(['page']).out.trim() === questionsUrl(askedDir(cliHome)));
  ok('cli: no verb prints the usage and exits 1', cli([]).code === 1);
  const linked = join(tmpDir('asked-link-'), 'current');
  symlinkSync(join(SCRIPTS, '..'), linked, 'junction');
  const viaLink = spawnSync(process.execPath, [join(linked, 'scripts', 'asked.mjs'), 'list', '--all'], { cwd: cliDir, encoding: 'utf8', env: { ...ENV, CLAUDE_HOME: cliHome } });
  ok('cli: run through a junction like the published runtime, it still runs', viaLink.status === 0 && viaLink.stdout.includes('flatland'));

  const calls = [];
  const notifyDir = tmpDir('asked-notify-');
  const nrec = addQuestion(notifyDir, { project: 'p', session: 's', words: 'Why is it red?', message: 'Why is it red?' });
  ok('notify: nothing is sent while notifications are off', notifyAnswered(notifyDir, nrec, (t, b) => calls.push([t, b])) === false && calls.length === 0);
  writeConfig(notifyDir, { notify: true });
  ok('notify: with notifications on, one is sent naming the question', notifyAnswered(notifyDir, nrec, (t, b) => calls.push([t, b])) === true && calls.length === 1 && calls[0][1] === 'Why is it red?');

  const brief = script('survey.mjs', ['--brief'], repoDir, { CLAUDE_HOME: home });
  ok('/standup: the briefing carries one Your questions line with the web UI address', /Your questions: .*still unanswered/.test(brief.out) && brief.out.includes(questionsUrl(storeDir)));
  const start = hook('housekeeping.mjs', { hook_event_name: 'SessionStart' }, repoDir);
  ok('session start: the housekeeping reminders carry the same line', /still unanswered: open /.test(start.out));
} finally {
  cleanup();
}

done();
