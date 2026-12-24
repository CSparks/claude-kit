// riders (KIT-T1821, KIT-D185): a script added after a session started still runs in it, riding on a hook the session already has
// wired, and runs once. The session's wiring is the OLD one: only the carrier lines, through the launcher that loads the published
// runtime. Run: node hooks/riders.test.mjs

import { spawnSync } from 'node:child_process';
import { appendFileSync, cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ENV, HOOKS, adopted, cleanup, reporter, tmpDir } from './test-harness.mjs';
import { RIDERS, blockedContext, dueNow, isRider, mergeStdout, ridersFor } from './lib/riders.mjs';
import { askedDir, readState } from './lib/asked-store.mjs';

const { ok, done } = reporter('riders');
const RUN = `${process.pid}-${Date.now()}`;
const store = askedDir(ENV.CLAUDE_HOME);
const STUB_CARRIERS = ['capture-prompt.mjs', 'broken-crate-notice.mjs', 'flush.mjs', 'orient.mjs'];

const wiredCommands = () => Object.entries(JSON.parse(readFileSync(join(HOOKS, 'hooks.json'), 'utf8')).hooks).flatMap(([event, groups]) => groups.flatMap((g) => (g.hooks || []).map((h) => ({ event, matcher: g.matcher, script: /compat-run\.mjs"?\s+(\S+\.mjs)/.exec(h.command || '')?.[1] }))));

try {
  const wired = wiredCommands();
  ok('wiring: every carrier is wired exactly once for its event, with no matcher', RIDERS.every((r) => wired.filter((w) => w.event === r.event && w.script === r.carrier && !w.matcher).length === 1));
  ok('wiring: no rider is wired on its own, so none can run twice', RIDERS.every((r) => !wired.some((w) => w.script === r.script)));
  ok('riders: a carrier names its riders in order, a rider is known as one', ridersFor('UserPromptSubmit', 'capture-prompt.mjs').map((r) => r.script).join() === 'web-ui-ensure.mjs,asked-capture.mjs,uat-due-notice.mjs,capability-stale-notice.mjs,reply-shape-notice.mjs,habit-reminder-notice.mjs,check-fault-notice.mjs' && isRider('asked-gate.mjs') && !isRider('flush.mjs'));

  const state = tmpDir('riders-state-');
  process.env.CLAUDE_KIT_TURN_STATE = state;
  ok('throttle: a rider runs, then not again inside its window, then again after it', dueNow('x.mjs', 1000, 10000) && !dueNow('x.mjs', 1000, 10500) && dueNow('x.mjs', 1000, Date.now() + 5000));
  const one = JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: 'first' } });
  const two = JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: 'second' } });
  ok('merge: one output passes unchanged, two context objects become one, plain text joins by line', mergeStdout(['', one]) === one && JSON.parse(mergeStdout([one, two])).hookSpecificOutput.additionalContext === 'first\nsecond' && mergeStdout(['a\n', 'b\n']) === 'a\nb\n');
  ok('merge: a blocking call carries the rider context on stderr', blockedContext([two, '']) === 'second');
  const told = JSON.stringify({ systemMessage: 'for Chris', hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: 'third' } });
  const withTold = JSON.parse(mergeStdout([one, told]));
  ok('merge: a later hook\'s systemMessage is kept beside the joined context', withTold.systemMessage === 'for Chris' && withTold.hookSpecificOutput.additionalContext === 'first\nthird', JSON.stringify(withTold));
  const mixed = JSON.parse(mergeStdout(['plain line\n', told]));
  ok('merge: plain text beside a systemMessage keeps both, the text as context', mixed.systemMessage === 'for Chris' && mixed.hookSpecificOutput.additionalContext === 'plain line\nthird', JSON.stringify(mixed));
  ok('control: two context objects with no systemMessage carry none', !('systemMessage' in JSON.parse(mergeStdout([one, two]))));

  const runtime = tmpDir('riders-rt-');
  const sealed = join(runtime, 'current');
  cpSync(HOOKS, join(sealed, 'hooks'), { recursive: true, filter: (src) => !/\.test\.mjs$/.test(src) });
  cpSync(join(HOOKS, '..', 'scripts'), join(sealed, 'scripts'), { recursive: true, filter: (src) => !/\.test\.mjs$/.test(src) });
  for (const carrier of STUB_CARRIERS) writeFileSync(join(sealed, 'hooks', carrier), 'process.exit(0);\n');
  const plugin = tmpDir('riders-plugin-');
  mkdirSync(join(plugin, 'hooks'));
  cpSync(join(HOOKS, 'compat-run.mjs'), join(plugin, 'hooks', 'compat-run.mjs'));
  const launch = (script, payload, cwd) => {
    const r = spawnSync(process.execPath, [join(plugin, 'hooks', 'compat-run.mjs'), script], {
      input: JSON.stringify(payload), cwd, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_RUNTIME: runtime, CLAUDE_KIT_LIVE: '', CLAUDE_KIT_TURN_STATE: state },
    });
    return { code: r.status, out: r.stdout || '', err: r.stderr || '' };
  };
  const mine = (sid) => readState(store).records.filter((r) => r.session === sid);
  const repoDir = adopted(false);
  const transcriptDir = tmpDir('riders-tr-');

  const sid = `prompt-${RUN}`;
  const transcript = join(transcriptDir, 'a.jsonl');
  writeFileSync(transcript, '');
  const prompt = (text) => launch('capture-prompt.mjs', { hook_event_name: 'UserPromptSubmit', session_id: sid, cwd: repoDir, transcript_path: transcript, prompt: text }, repoDir);
  const first = prompt('Why is the build slow?');
  ok('old wiring: a prompt through the old capture-prompt line records the question and tells the session how to answer', first.code === 0 && mine(sid).length === 1 && first.out.includes('asked answer'));
  const again = prompt('Why is the build slow?');
  ok('no double capture: the same prompt again is still one record and prints nothing new', again.code === 0 && mine(sid).length === 1 && !again.out.includes('asked answer'));
  const stale = launch('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: sid, cwd: repoDir, transcript_path: transcript, prompt: 'Where is the cache?' }, repoDir);
  ok('no double capture: a line that names the rider itself does nothing, so a session that loaded it records nothing twice', stale.code === 0 && stale.out === '' && mine(sid).length === 1);

  appendFileSync(transcript, `${JSON.stringify({ type: 'attachment', timestamp: new Date().toISOString(), attachment: { type: 'queued_command', prompt: 'And does the second lane work?', origin: { kind: 'human' } } })}\n`);
  const tool = () => launch('broken-crate-notice.mjs', { hook_event_name: 'PostToolUse', session_id: sid, cwd: repoDir, transcript_path: transcript, tool_name: 'Bash' }, repoDir);
  tool();
  ok('old wiring: a message typed during a turn is recorded at the next tool call through the old line', mine(sid).length === 2);
  tool();
  ok('no double capture: the next tool call adds nothing', mine(sid).length === 2);

  const stop = () => launch('flush.mjs', { hook_event_name: 'Stop', session_id: sid, cwd: repoDir, transcript_path: transcript }, repoDir);
  const blocked = stop();
  ok('old wiring: a stop with unanswered questions is blocked through the old line, once', blocked.code === 2 && /Unanswered question/.test(blocked.err) && stop().code === 0);
  const cleanSid = `clean-${RUN}`;
  const cleanTranscript = join(transcriptDir, 'clean.jsonl');
  writeFileSync(cleanTranscript, '');
  ok('old wiring: a stop of a session with no question passes', launch('flush.mjs', { hook_event_name: 'Stop', session_id: cleanSid, cwd: repoDir, transcript_path: cleanTranscript }, repoDir).code === 0);
  ok('heartbeat: the riders left their markers, so the wiring check does not call them missing', existsSync(join(state, 'gate-heartbeats', sid, 'run.Stop.asked-gate.mjs')) && existsSync(join(state, 'gate-heartbeats', sid, 'run.UserPromptSubmit.asked-capture.mjs')));
} finally {
  cleanup();
}
done();
