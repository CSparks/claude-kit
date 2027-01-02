// block-triage (KIT-T920, KIT-D154): every gate block ends with the "process failure or kit bug?" line.
// The shared footers carry it, every hook source that can exit 2 reaches one of them, and two real gates
// print it on a live block.
// Run: node hooks/block-triage.test.mjs

import { readdirSync, readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';

import { LEGACY_HOOKS, hookFile } from './legacy/lib/hook-file.mjs';
import { ENV, HOOKS, cleanup, git, identify, reporter, repo } from './test-harness.mjs';
import { TRIAGE_ANSWERS, TRIAGE_LINE, TRIAGE_SHORT, stripTriage, triageFooter, triageText } from './lib/block-triage.mjs';
import { excludeFooter } from './lib/exclusions.mjs';
import { agentTranscript } from './lib/hook-transcript.mjs';
import { rulesInFull } from './lib/rule-block.mjs';

const { ok, done } = reporter('block-triage');

// Hook sources that exit 2 without a gate block to annotate.
const NOT_A_GATE = new Map([
  ['lib/excluded-trees.mjs', 'refuses a kit CLI tool (q, cap, t) in an excluded tree; no hook block'],
]);
// A gate whose text is built by a helper module of its own.
const MESSAGE_MODULE = new Map([['question-brief-audit.mjs', 'lib/question-audit.mjs'], ['question-gates.mjs', 'lib/question-gates-run.mjs'], ['compat-core.mjs', 'lib/hand-write-timeout.mjs']]);
const REACHES_FOOTER = /\b(?:excludeFooter|triageFooter|triageText)\(|\bTRIAGE_LINE\b/; // a call, so a bare import or re-export does not count

try {
  ok('the line names all four answers and their remedies', TRIAGE_ANSWERS.every((a) => TRIAGE_LINE.includes(a)) && TRIAGE_ANSWERS.length === 4 && /KIT-D145/.test(TRIAGE_LINE) && /open ticket id and the agent/.test(TRIAGE_LINE));
  ok('a process failure is filed in the kit store by default', /PROCESS FAILURE[^.]*claude-kit store by default/.test(TRIAGE_LINE) && /KIT-D191/.test(TRIAGE_LINE));
  ok('gate too strict: satisfy the block, record it with the command, loosening goes to the maintainer, never an exclusion', /GATE TOO STRICT[^]*satisfy it as written[^]*gate-strictness mark <check-id> stopped[^]*never add an exclusion[^]*maintainer first/.test(TRIAGE_LINE) && /gate-strictness mark/.test(TRIAGE_SHORT));
  const NO_FOLLOW_UP = /no ticket|no (?:new )?dispatch(?! *\.)|counted only/i;
  const refusalRule = (text) => text.slice(text.search(/refusal that already stopped/)).split(/KNOWN KIT BUG|KIT BUG \(/)[0];
  ok('the full rule gives a stopped refusal a root cause, a prevention, a ticket and a dispatch this turn, through the coordinator for a subagent', /still your process failure[^]*root cause[^]*prevention for future agents this turn[^]*open ticket for the same shape, or file one, and dispatch[^]*subagent reports it to its coordinator/.test(refusalRule(TRIAGE_LINE)) && /reached the maintainer still gets a ticket and a fix agent/.test(refusalRule(TRIAGE_LINE)) && !NO_FOLLOW_UP.test(refusalRule(TRIAGE_LINE)));
  ok('the short line carries the same rule and never "no ticket"', /already stopped an act that was your process failure[^]*prevention this turn[^]*ticket[^]*dispatch[^]*coordinator/.test(TRIAGE_SHORT) && !NO_FOLLOW_UP.test(refusalRule(TRIAGE_SHORT)));
  ok('every footer carries every answer', [triageFooter(), excludeFooter('store-grep')].every((f) => TRIAGE_ANSWERS.every((a) => f.includes(a))));
  ok('triageFooter carries the line', triageFooter().includes(TRIAGE_LINE));
  ok('excludeFooter carries the line for every check id', ['store-grep', 'file-length'].every((id) => excludeFooter(id).includes(TRIAGE_LINE)));

  const sources = [HOOKS, LEGACY_HOOKS].flatMap((dir) => [...readdirSync(dir), ...readdirSync(join(dir, 'lib')).map((f) => `lib/${f}`)])
    .filter((f) => f.endsWith('.mjs') && !f.endsWith('.test.mjs'));
  const blockers = sources.filter((f) => /process\.exit\(2\)/.test(readFileSync(hookFile(f), 'utf8')));
  ok('the scan finds the gates (more than a dozen sources exit 2)', blockers.length > 12);
  const textOf = (f) => { try { return readFileSync(hookFile(f), 'utf8'); } catch { return ''; } };
  const reaches = (f) => REACHES_FOOTER.test(textOf(f)) || (MESSAGE_MODULE.has(f) && REACHES_FOOTER.test(textOf(MESSAGE_MODULE.get(f))));
  const missing = blockers.filter((f) => !NOT_A_GATE.has(f) && !reaches(f));
  ok(`every hook that can exit 2 reaches a triage footer${missing.length ? ` (missing: ${missing.join(', ')})` : ''}`, missing.length === 0);
  ok('every exemption still exits 2 (no stale allowlist entry)', [...NOT_A_GATE.keys()].every((f) => blockers.includes(f)));

  const KIT = join(HOOKS, '..');
  const read = (f) => readFileSync(join(KIT, f), 'utf8');
  // The three answers, in order, in the text after `anchor`.
  const threeAnswers = (text, anchor) => {
    const tail = text.slice(Math.max(0, text.search(anchor)));
    return /process failure[\s\S]*?kit bug[\s\S]*?known kit bug[\s\S]*?fix in progress/i.test(tail.slice(0, 1200));
  };
  const base = rulesInFull();
  ok('the base contract states the triage rule with its decision id and all three answers', /Triage every block: [^\n]*\(KIT-D154/.test(base) && threeAnswers(base, /Triage every block/));
  const agentDefs = readdirSync(join(KIT, 'agents')).filter((f) => f.endsWith('.md') && f !== 'README.md');
  ok('every agent definition carries the triage section with all three answers', agentDefs.length >= 10 && agentDefs.every((f) => threeAnswers(read(`agents/${f}`), /## Hook blocks — triage first \(KIT-D154\)/)));
  ok('the dispatching commands put the triage line, with all three answers, in every brief', ['commands/work.md', 'commands/drain.md'].every((f) => threeAnswers(read(f), /On ANY hook block, say in your next reply/)));

  const live = (name, dir, input) => spawnSync(process.execPath, [hookFile(name)], { input: JSON.stringify(input), cwd: dir, encoding: 'utf8', env: ENV });
  const d = identify(repo());
  mkdirSync(join(d, '.ai'));
  git(['commit', '--allow-empty', '-q', '-m', 'seed'], d);
  const blockedQuery = live('query-gate.mjs', d, { tool_input: { command: 'grep -rn physics .ai/decisions/' } });
  ok('a live query-gate block prints the triage line', blockedQuery.status === 2 && blockedQuery.stderr.includes(TRIAGE_LINE));
  const blockedBranch = live('branch-guard.mjs', d, { tool_input: { command: 'git checkout -b feature/x' } });
  ok('a live branch-guard block prints the triage line', blockedBranch.status === 2 && blockedBranch.stderr.includes(TRIAGE_LINE));
  const allowed = live('query-gate.mjs', d, { tool_input: { command: 'npm run build' } });
  ok('control: an allowed command prints no triage line', allowed.status === 0 && !allowed.stderr.includes('BLOCK TRIAGE'));

  // Once per session: the full rule until the transcript shows it reached the agent, then the short line.
  const transcript = (entries) => {
    const f = join(d, `tx-${Math.random().toString(36).slice(2)}.jsonl`);
    writeFileSync(f, entries.map((e) => JSON.stringify(e)).join('\n') + '\n');
    return f;
  };
  const toolError = { type: 'user', message: { role: 'user', content: [{ type: 'tool_result', is_error: true, content: `BLOCKED: x\n${TRIAGE_LINE}` }] } };
  const shown = transcript([{ type: 'user', message: { role: 'user', content: 'hi' } }, toolError]);
  const unseen = transcript([
    { type: 'user', message: { role: 'user', content: 'hi' } },
    { type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: TRIAGE_LINE }] } },
    { type: 'attachment', attachment: { type: 'hook_success', stdout: TRIAGE_LINE } },
  ]);
  ok('the short line names all three answers and is not the full rule', TRIAGE_ANSWERS.every((a) => TRIAGE_SHORT.includes(a)) && !TRIAGE_SHORT.includes(TRIAGE_LINE) && TRIAGE_SHORT.length < TRIAGE_LINE.length / 2);
  ok('no transcript: the full rule', triageText('') === TRIAGE_LINE);
  ok('a transcript that never showed the rule to the agent: the full rule', triageText(unseen) === TRIAGE_LINE);
  ok('a transcript whose tool error carried the rule: the short line', triageText(shown) === TRIAGE_SHORT);
  ok('stripTriage removes either form', !/BLOCK TRIAGE/.test(stripTriage(`a ${TRIAGE_LINE} b`)) && !/BLOCK TRIAGE/.test(stripTriage(`a ${TRIAGE_SHORT} b`)));
  const sideDir = join(shown.replace(/\.jsonl$/, ''), 'subagents');
  mkdirSync(sideDir, { recursive: true });
  const side = join(sideDir, 'agent-a1.jsonl');
  writeFileSync(side, `${JSON.stringify({ type: 'user', message: { role: 'user', content: 'brief' } })}\n`);
  ok('a subagent reads its own transcript, not the main one', agentTranscript({ transcript_path: shown, agent_id: 'a1' }) === side && agentTranscript({ transcript_path: shown }) === shown && agentTranscript({ transcript_path: side, agent_id: 'a1' }) === side);
  ok('a subagent whose own transcript never showed the rule gets the full rule though the main one did', triageText(agentTranscript({ transcript_path: shown, agent_id: 'a1' })) === TRIAGE_LINE);
  const subBlock = live('query-gate.mjs', d, { transcript_path: shown, agent_id: 'a1', tool_input: { command: 'grep -rn physics .ai/decisions/' } });
  ok('a live subagent block prints the full rule its own transcript lacks', subBlock.status === 2 && subBlock.stderr.includes(TRIAGE_LINE));
  const firstBlock = live('query-gate.mjs', d, { transcript_path: unseen, tool_input: { command: 'grep -rn physics .ai/decisions/' } });
  ok('a live block early in a session prints the full rule', firstBlock.status === 2 && firstBlock.stderr.includes(TRIAGE_LINE));
  const laterBlock = live('query-gate.mjs', d, { transcript_path: shown, tool_input: { command: 'grep -rn physics .ai/decisions/' } });
  ok('a live block after the rule was shown prints only the short line', laterBlock.status === 2 && laterBlock.stderr.includes(TRIAGE_SHORT) && !laterBlock.stderr.includes(TRIAGE_LINE));
} finally {
  cleanup();
}

done();
