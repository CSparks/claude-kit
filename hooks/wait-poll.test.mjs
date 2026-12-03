// wait-poll (KIT-T355): re-reading a background-task output file more than twice and sleep/check
// loops around a build file warn twice, then block on the third offence of a session. One read of a
// completed output passes. The rule text in docs/wait-rule.md rides in every agent definition.
// Run: node hooks/wait-poll.test.mjs

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync, execFileSync } from 'node:child_process';

import { ENV, HOOKS, ROOT, adopted, cleanup, hook, reporter, repo, tmpDir } from './test-harness.mjs';
import { hiddenBehindQuotes } from './hidden-command-cases.mjs';

const { ok, done } = reporter('wait-poll');
const OUT = "C:/Users/x/AppData/Local/Temp/claude/proj/sess/tasks/bk1.output";
const BACKSLASHED = OUT.replaceAll('/', String.fromCharCode(92));

try {
  const wiring = JSON.parse(readFileSync(join(HOOKS, 'hooks.json'), 'utf8'));
  const entry = wiring.hooks.PreToolUse.find((e) => e.hooks.some((h) => h.command.includes('wait-poll')));
  ok('wired into hooks.json for Read, Bash and PowerShell', !!entry && ['Read', 'Bash', 'PowerShell'].every((t) => entry.matcher.includes(t)));

  const state = tmpDir('wp-state-');
  const mk = (tool, input, sid) => ({ tool_name: tool, session_id: sid, tool_input: input });
  const run = (d, payload) => hook('wait-poll.mjs', payload, d, { CLAUDE_KIT_TURN_STATE: state });
  const read = (d, sid, f = OUT) => run(d, mk('Read', { file_path: f }, sid));
  const bash = (d, sid, command) => run(d, mk('Bash', { command }, sid));

  const d = adopted(false);
  ok('one Read of a completed task output passes silently', (() => { const r = read(d, 'neg1'); return r.code === 0 && r.out === ''; })());
  ok('a second Read still passes silently', (() => { const r = read(d, 'neg1'); return r.code === 0 && r.out === ''; })());
  ok('reading many DIFFERENT output files passes', ['a', 'b', 'c', 'd'].every((n) => read(d, 'neg2', OUT.replace('bk1', n)).code === 0));
  ok('reading an ordinary file many times passes', [1, 2, 3, 4].every(() => read(d, 'neg3', join(d, 'foo.ts')).code === 0));
  ok('backslash and forward-slash spellings count as the same file', [1,2,3].map((i) => read(adopted(false), 'bs', i % 2 ? OUT : BACKSLASHED).code).every((c) => c === 0) && (() => { const d2 = adopted(false); read(d2, 'bs2', OUT); read(d2, 'bs2', BACKSLASHED); return /offence 1/.test(read(d2, 'bs2', OUT).out); })());
  ok('one cat of a task output passes', bash(d, 'neg4', `cat "${OUT}"`).code === 0);
  ok('a bare sleep with no build-file check passes', bash(d, 'neg5', 'sleep 2 && echo done').code === 0);
  ok('a filtered one-call test run passes', bash(d, 'neg6', 'cargo t -p x 2>&1 | grep -E "^test result|FAILED|panicked"').code === 0);

  const third = read(d, 'neg1');
  ok('3rd Read of the same output file warns (offence 1)', third.code === 0 && /WARNING \(offence 1/.test(third.out) && third.out.includes('docs/wait-rule.md'));
  ok('4th warns (offence 2)', /offence 2/.test(read(d, 'neg1').out) && read(d, 'neg1').code === 2);

  const hiddenReads = hiddenBehindQuotes(`cat "${OUT}"`);
  const hid = adopted(false);
  const hiddenResults = [...hiddenReads, ...hiddenReads, hiddenReads[0]].map((c) => bash(hid, 'hid1', c));
  ok('KIT-T705: re-reads of one task output hidden behind an escaped quote or a $\'…\' string still count and block', hiddenResults.slice(0, 2).every((r) => r.code === 0) && hiddenResults[4].code === 2);

  const sid = 'pos1';
  const results = [1, 2, 3, 4, 5].map(() => read(d, sid));
  const blocked = results[4];
  ok('Read x2 free, 3rd and 4th warn, 5th (offence 3) blocks citing the rule', results.slice(0, 4).every((r) => r.code === 0) && blocked.code === 2
    && /BLOCKED \(offence 3\)/.test(blocked.out) && /Handoff block/.test(blocked.out) && !/max timeout|run_in_background/.test(blocked.out) && blocked.out.includes('wait-poll') && blocked.out.includes('.claude-kit-ignore.yaml'));

  const e = adopted(false);
  const cats = [1, 2, 3, 4, 5].map(() => bash(e, 'pos2', `tail -n 20 ${OUT}`));
  ok('repeated tail of one output file blocks on offence 3', cats.slice(0, 4).every((r) => r.code === 0) && cats[4].code === 2);

  const f = adopted(false);
  const loops = ['until grep -q "test result" /tmp/build.log; do sleep 5; done', 'while [ ! -s target/out.log ]; do sleep 3; done', 'sleep 60; tail -20 build.log'];
  const lr = loops.map((c) => bash(f, 'pos3', c));
  ok('sleep loops around a build/output file warn, warn, then block', lr[0].code === 0 && /offence 1/.test(lr[0].out) && lr[1].code === 0 && lr[2].code === 2);
  const prose = 'node scripts/t.mjs notes KIT-T1 "a sleep 5 then tail build.log loop"';
  ok('KIT-T785: sleep and a build-file check inside a data command argument is not a poll', [1, 2, 3, 4].every((i) => bash(adopted(false), `prose${i}`, prose).code === 0));
  ok('KIT-T785 control: sleep outside the quotes of a git line is still an offence', /offence 1/.test(bash(adopted(false), 'prose5', 'git commit -m "x" && sleep 5 && tail build.log').out));
  const FINISH_LOOP = 'until grep -q "run-42" /d/dev/x/target/broker/finished.log; do sleep 5; done';
  ok('KIT-T1309: a main-thread loop checking only target/broker/finished.log is not an offence', [1, 2, 3, 4].every((i) => bash(adopted(false), `fl${i}`, FINISH_LOOP).code === 0 && bash(adopted(false), `fl${i}`, FINISH_LOOP).out === ''));
  const agentLoop = (sid) => run(adopted(false), { tool_name: 'Bash', session_id: sid, agent_id: 'agentW', tool_input: { command: FINISH_LOOP } });
  ok('KIT-T1309 control: a subagent looping on finished.log is still an offence', /offence 1/.test(agentLoop('fl-agent').out));
  ok('KIT-T1309 control: a main-thread loop on finished.log plus a build log is still an offence', /offence 1/.test(bash(adopted(false), 'fl-mixed', 'until grep -q ok target/broker/finished.log && tail build.log; do sleep 5; done').out));
  const FINISH_BLOCKED = [1, 2, 3].map(() => run(d, { tool_name: 'Bash', session_id: 'fl-block', agent_id: 'agentZ', tool_input: { command: FINISH_LOOP } }));
  ok('KIT-T1309: the block message names the sanctioned Monitor form', FINISH_BLOCKED[2].code === 2 && FINISH_BLOCKED[2].out.includes('tail -F target/broker/finished.log | grep --line-buffered'));
  ok('PowerShell Start-Sleep loop is an offence', /offence 1/.test(bash(adopted(false), 'pos4', 'while (-not (Test-Path target\out.log)) { Start-Sleep 5 }').out));
  const WORD_LIST = 'for d in sleep demonic; do q gates reply --draft target/t1733-draft-$d.txt > target/t1733-$d.txt 2>&1; wc -l target/t1733-$d.txt; done';
  const wl = adopted(false);
  ok('KIT-T1738: the word sleep in a for-loop word list is no sleep command, never an offence', [1, 2, 3, 4].every(() => { const r = bash(wl, 'wordlist', WORD_LIST); return r.code === 0 && r.out === ''; }));
  const cmd = adopted(false);
  const commandSleeps = ['while [ ! -s target/out.log ]; do sleep 5; done', 'sleep 10 && tail target/out.log', 'echo go; sleep 10 || cat build.log'].map((c) => bash(cmd, 'cmdpos', c));
  ok('KIT-T1738 control: a sleep in command position (after do, at line start, after ;) still warns, warns, then blocks', /offence 1/.test(commandSleeps[0].out) && /offence 2/.test(commandSleeps[1].out) && commandSleeps[2].code === 2);

  const doneOut = join(tmpDir('wp-done-'), 'bk9.output');
  writeFileSync(doneOut, 'wait: j-1 passed\n[exited with code 0]\n');
  const h = adopted(false);
  ok('KIT-D115: re-reading a FINISHED task output is never polling', [1, 2, 3, 4, 5, 6].every(() => read(h, 'fin1', doneOut).code === 0 && read(h, 'fin1', doneOut).out === ''));
  const liveOut = join(tmpDir('wp-live-'), 'bk8.output');
  writeFileSync(liveOut, 'wait: j-1 running\n');
  ok('negative: re-reading a task output with no exit marker still blocks', [1, 2, 3, 4, 5].map(() => read(adopted(false) && h, 'fin2', liveOut)).pop().code === 2);
  const agentRead = (agent, f) => run(h, { tool_name: 'Read', session_id: 'shared', agent_id: agent, tool_input: { file_path: f } });
  ok('each subagent has its own count: two agents sharing a session each read an output twice and pass', ['a1', 'a2', 'a3', 'a4'].every((a) => agentRead(a, liveOut.replace('bk8', 'bk7')).code === 0 && agentRead(a, liveOut.replace('bk8', 'bk7')).code === 0));
  ok('negative: one agent re-reading the same live output past the limit is still blocked', [1, 2, 3, 4, 5].map(() => agentRead('a9', liveOut)).pop().code === 2);

  const movedOut = join(tmpDir('wp-moved-'), 'bk6.output');
  writeFileSync(movedOut, '');
  const movedReads = [1, 2, 3, 4, 5].map(() => read(h, 'moved1', movedOut));
  ok('KIT-T1104: two Reads of a run the harness moved to the background pass, the third and fourth warn, the fifth blocks', movedReads.slice(0, 4).every((r) => r.code === 0) && movedReads[4].code === 2);
  ok('KIT-T1104: the warning and the block name the 180 s window and what to do with a moved call', /at 180 s/.test(movedReads[2].out) && /moved to the background/.test(movedReads[4].out) && /Handoff/.test(movedReads[4].out));
  ok('KIT-T1104: the same file is free to read once its exit marker is written', (() => { writeFileSync(movedOut, '[exited with code 0]\n'); return read(h, 'moved1', movedOut).code === 0; })());

  const g = adopted(false);
  writeFileSync(join(g, '.claude-kit-ignore.yaml'), 'wait-poll:\n  - "**/tasks/**"\n');
  ok('.claude-kit-ignore.yaml glob excludes an output file', [1, 2, 3, 4, 5].every(() => read(g, 'ex1', OUT).code === 0));
  ok('in-source marker excludes a sleep loop', bash(adopted(false), 'ex2', 'sleep 5; tail build.log  # claude-kit-ignore wait-poll').out === '');

  ok('unadopted repo is never touched', [1, 2, 3, 4, 5].every(() => read(repo(), 'un1').code === 0));
  const bad = spawnSync(process.execPath, [join(HOOKS, 'wait-poll.mjs')], { input: '{not json', cwd: d, encoding: 'utf8', env: ENV });
  ok('malformed stdin fails open', bad.status === 0);

  const rule = readFileSync(join(ROOT, 'docs', 'wait-rule.md'), 'utf8');
  const agents = execFileSync('git', ['ls-files', 'agents'], { cwd: ROOT, encoding: 'utf8' }).split('\n').filter((x) => x.endsWith('.md') && !x.endsWith('README.md'));
  ok('KIT-T1104: the rule names the 180 s harness window, the 170 s run limit and the moved-to-background procedure', /at 180 s whatever its `timeout`/.test(rule) && /about 170 s/.test(rule) && /"moved to the background"[^\n]*Handoff/.test(rule) && !/5 minutes is scoped/.test(rule));
  ok('every agent definition carries docs/wait-rule.md verbatim', agents.length >= 10 && agents.every((a) => readFileSync(join(ROOT, a), 'utf8').includes(rule)));
  ok('work and drain briefs carry the wait rule', ['commands/work.md', 'commands/drain.md'].every((c) => readFileSync(join(ROOT, c), 'utf8').includes('docs/wait-rule.md')));
} finally {
  cleanup();
}

done();
