// asked-wrapped (KIT-T2021): text that reaches a session wrapped by the harness (a message from another Claude session, an
// agent's hand-back, a task notice, a hook reminder) or carried by an entry whose origin is not the maintainer is never his
// question; the words he typed around such a block still are. Run: node hooks/asked-wrapped.test.mjs

import { ENV, adopted, cleanup, hook, reporter } from './test-harness.mjs';
import { humanMessages } from './legacy/lib/asked-scan.mjs';
import { askedDir, readState } from './lib/asked-store.mjs';

const { ok, done } = reporter('asked-wrapped');
const RUN = `${process.pid}-${Date.now()}`;

const XSESSION = '<cross-session-message from="uds:\\\\.\\pipe\\LOCAL\\cc-msg-908881d1" from-name="Game UI screen redesign" from-mode="prompting">\nAre you the session with uncommitted edits in D:\\dev\\gridiron-blitz\\rapid-game?\n</cross-session-message>';
const PEER = '<agent-message from="a966d9733e1aad33c">\n[Subagent hand-back] Do we need the second lane?\n</agent-message>';
const NOTICE = '<task-notification>\n<task-id>ab97ed429660a94c5</task-id>\n<summary>Why does the mesher drop the east bend?</summary>\n</task-notification>';
const REMINDER = '<system-reminder>\nIs the census green?\n</system-reminder>';
const CHANNEL = '<channel source="slack" chat_id="C1">\nCan you explain why the build is red?\n</channel>';
const HIS = 'Why is the census red?';

const user = (text, origin) => ({ type: 'user', timestamp: '2026-12-17T18:04:05.000Z', message: { role: 'user', content: text }, ...(origin ? { origin: { kind: origin } } : {}) });
const texts = (entries) => humanMessages(entries).map((m) => m.text);

try {
  for (const [name, block] of [['a message from another Claude session', XSESSION], ['an agent hand-back', PEER], ['a task notice', NOTICE], ['a hook reminder', REMINDER], ['a channel message', CHANNEL]]) {
    ok(`scan: ${name} alone is not his message`, texts([user(block)]).length === 0);
    ok(`scan: his words after ${name} are his message, without the block`, texts([user(`${block}\n\n${HIS}`)]).join('|') === HIS);
    ok(`scan: his words before ${name} are his message, without the block`, texts([user(`${HIS}\n\n${block}`)]).join('|') === HIS);
  }
  ok('scan: a block that never closes is cut to the end, his words before it kept', texts([user(`${HIS}\n<cross-session-message from="x">\nAre you the session?`)]).join('|') === HIS);
  for (const origin of ['peer', 'task-notification', 'auto-continuation', 'scheduled']) {
    ok(`scan: an entry whose origin is ${origin} is not his, plain words and all`, texts([user('Why did the build stop?', origin)]).length === 0);
  }
  ok('scan: an entry whose origin is human is his', texts([user(HIS, 'human')]).join('|') === HIS);
  ok('scan: a tag he types inside his own sentence is kept', texts([user('Why does <agent-message> show in the log?')]).join('|') === 'Why does <agent-message> show in the log?');

  const repoDir = adopted(false);
  const store = askedDir(ENV.CLAUDE_HOME);
  const sid = `wrapped-${RUN}`;
  const prompt = (text) => hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: sid, cwd: repoDir, prompt: text }, repoDir);
  const mine = () => readState(store).records.filter((r) => r.session === sid);
  const quiet = prompt(XSESSION);
  ok('hook: a prompt that is only a message from another session records nothing and prints nothing', mine().length === 0 && quiet.code === 0 && quiet.out.trim() === '');
  prompt(`${XSESSION}\n${HIS}`);
  const recorded = mine();
  ok('hook: a prompt carrying another session\'s message and his question records his question only, his words as the message', recorded.length === 1 && recorded[0].words === HIS && recorded[0].message === HIS);
} finally {
  cleanup();
}

done();
