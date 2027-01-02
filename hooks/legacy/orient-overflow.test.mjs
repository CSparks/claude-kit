// orient overflow (KIT-T1463): the start text stays inside 9,500 BYTES with the cost line counted, the rules block and the
// stale warning are never shortened, and the lists of finished runs, built-less rulings and unpromoted decisions shrink to a
// count and one command. Run: node hooks/orient-overflow.test.mjs

import { mkdirSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, reporter, tmpDir } from '../test-harness.mjs';
import { COST_LINE_RESERVE_BYTES, ORIENT_BUDGET_BYTES, fitOrientation } from './lib/orient-budget.mjs';
import { RULES_APART_ENV, ruleBlockText } from '../lib/rule-block.mjs';
import { projectSlug } from '../orphan-shells.mjs';

const { ok, done } = reporter('orient-overflow');
const ROWS = 110;
const ORPHAN_SHELL_AGE_MIN = 90;
const MS_PER_MIN = 60000;
const MS_PER_S = 1000;
const bytes = (s) => Buffer.byteLength(s, 'utf8');
const block = ruleBlockText();

try {
  const unit = (rows, line) => Array.from({ length: rows }, (_, i) => line(i));
  const synthetic = [
    block, '=== PROJECT ORIENTATION ===',
    '--- OPEN, awaiting a bill of work: ended workers left work open ---', ...unit(ROWS, (i) => `  KIT-T${i}: RETIRED WITH HANDOFF — a long line about what the worker left open, with an em dash —`),
    '--- RULED, NOT BUILT (decisions) ---', ...unit(ROWS, (i) => `  KIT-D${i} (3d) a ruling that nothing builds yet — ${'words '.repeat(6)}`),
    '--- UNPROMOTED KIT/FRAMEWORK DECISIONS ---', ...unit(ROWS, (i) => `  RG-D${i} a framework decision awaiting promotion — ${'words '.repeat(6)}`),
  ].join('\n');
  const fit = fitOrientation(synthetic, { pointer: ' — full: /tmp/orient.txt' });
  ok(`${ROWS}-row lists fit ${ORIENT_BUDGET_BYTES - COST_LINE_RESERVE_BYTES} bytes with the cost line reserved (${bytes(fit.text)} bytes)`, bytes(fit.text) <= ORIENT_BUDGET_BYTES - COST_LINE_RESERVE_BYTES);
  ok('the rules block survives whole and first', fit.text.startsWith(`${block}\n`));
  ok('the finished-runs list becomes a count and one command', /--- OPEN, awaiting a bill of work[^\n]*\n(?:  [^\n]*\n){0,2}  … \(\+\d+ lines\) — `q open`/.test(fit.text));
  ok('the rulings list becomes a count and one command', /--- RULED, NOT BUILT[^\n]*\n(?:  [^\n]*\n){0,2}  … \(\+\d+ lines\) — `t revise <id> --ticket <ticket>`/.test(fit.text));
  ok('the unpromoted decisions list becomes a count and one command', /--- UNPROMOTED KIT\/FRAMEWORK DECISIONS[^\n]*\n(?:  [^\n]*\n){0,2}  … \(\+\d+ lines\) — `q recent 30d`/.test(fit.text));
  const decisions = [block, '--- Decisions (recent) ---', ...unit(8, (i) => `  KIT-D${i} (2d) a recent ruling — ${'words '.repeat(8)}`), '  +40 more — q recent 30d'].join('\n');
  const decisionsFit = fitOrientation(decisions, { budget: bytes(decisions) - 200, pointer: ' — full: /tmp/orient.txt' });
  ok('a shortened recent-decisions list still names `q recent 30d`', /--- Decisions \(recent\) ---\n  [^\n]*\n  … \(\+\d+ lines\) — `q recent 30d`/.test(decisionsFit.text));
  const multibyte =['--- Open work ---', ...unit(160, () => `  ${'—'.repeat(40)}`)].join('\n');
  ok('size counts bytes, not characters', multibyte.length < ORIENT_BUDGET_BYTES && bytes(multibyte) > ORIENT_BUDGET_BYTES && bytes(fitOrientation(multibyte, { budget: ORIENT_BUDGET_BYTES }).text) <= ORIENT_BUDGET_BYTES);

  const longPointer = ` — full: C:\\Users\\someone\\AppData\\Local\\Temp\\kit-hooks-plugin-abcdef\\.cache\\orient-project.txt`;
  const small = ['--- Recent commits ---', '  abc1234 one', '--- Open work ---', '  T-1 x'];
  const inFlight = ['--- In-flight agents (delegated work) ---', '  live01  in-flight  fix 3 sim regressions', '  live02  done  audit road topology'];
  const guide = ['--- SEARCH WITH q, NOT grep/rg ---', ...unit(12, (i) => `  q guide line ${i} ${'words '.repeat(8)}`)];
  const tight = [...small, ...inFlight, ...guide].join('\n');
  const tightBudget = bytes(tight) - 600;
  const tightFit = fitOrientation(tight, { budget: tightBudget, pointer: longPointer });
  ok('a cut that would not shrink its block is skipped: the 2-row In-flight block keeps its rows while the q guide yields', tightFit.text.includes('live01  in-flight') && tightFit.text.includes('  abc1234 one') && bytes(tightFit.text) <= tightBudget);
  ok('no shortened block is larger than it was', tightFit.demoted.every((h) => h.startsWith('--- SEARCH WITH q')));

  const agentRow = (i) => `  live0${i}  in-flight  [opus] general-purpose  fix sim regression number ${i} in the lane host ${'detail '.repeat(4)}`;
  const busyFlight = ['--- In-flight agents (delegated work) ---', ...unit(3, agentRow)];
  const orphanRows = ['--- In-flight agents: ORPHAN background shells (stop them with TaskStop) ---', '  ORPHAN bhung0001 90m cargo nextest run --workspace -j 3 && echo done | unverified: no pid known'];
  const over = [block, ...busyFlight, ...orphanRows, ...guide].join('\n');
  const guideOnly = bytes(guide.join('\n')) - bytes([guide[0], `  … (+${guide.length - 1} lines)${longPointer}`].join('\n'));
  const overBudget = bytes(over) - guideOnly + 1;
  const overFit = fitOrientation(over, { budget: overBudget, pointer: longPointer });
  ok('over budget, the q search guide becomes a pointer first (KIT-D199)', /--- SEARCH WITH q[^\n]*\n  … \(\+12 lines\) — full:/.test(overFit.text) && bytes(overFit.text) <= overBudget);
  ok('over budget, the In-flight rows and the ORPHAN rows stay whole', busyFlight.concat(orphanRows).every((l) => overFit.text.includes(l)) && overFit.demoted.every((h) => h.startsWith('--- SEARCH WITH q')));
  ok('within budget nothing is shortened', fitOrientation(over, { budget: bytes(over), pointer: longPointer }).demoted.length === 0);

  const liveRow = (i) => `  [opus] general-purpose  a0${i}c22386  D--dev-other-project-${i}  idle ${i}m  job=fix (table: sonnet|opus)  a long brief about other work`;
  const liveBlock = ['--- LIVE agents on this machine, all sessions (3, none flagged) ---', ...unit(3, liveRow)];
  const withLive = [block, ...busyFlight, ...orphanRows, ...liveBlock, ...guide].join('\n');
  const afterGuide = bytes(withLive) - guideOnly + 1;
  const liveFit = fitOrientation(withLive, { budget: afterGuide - 1, pointer: longPointer });
  ok('over budget after the guide yields, the LIVE agents block shrinks to its header next (KIT-D200)', /--- LIVE agents[^\n]*\n  … \(\+3 lines\) — full:/.test(liveFit.text) && bytes(liveFit.text) < afterGuide - 1);
  ok('then the In-flight and ORPHAN rows stay whole', busyFlight.concat(orphanRows).every((l) => liveFit.text.includes(l)) && liveFit.demoted.every((h) => /^--- (SEARCH WITH q|LIVE agents)/.test(h)));
  const guideEnough = fitOrientation(withLive, { budget: afterGuide, pointer: longPointer });
  ok('when the guide alone is enough, the LIVE agents block stays whole', liveBlock.every((l) => guideEnough.text.includes(l)) && guideEnough.demoted.length === 1);
  ok('within budget the LIVE agents block is untouched', fitOrientation(withLive, { budget: bytes(withLive), pointer: longPointer }).text === withLive);

  const openWork = ['--- Open work ---', ...unit(8, (i) => `  KIT-T${i} an open ticket with a long title ${'words '.repeat(6)}`)];
  const fresh = ['!! FRESH COMMITS (last 60 min) — MAY BE ANOTHER LIVE SESSION in this repo:', ...unit(6, (i) => `  abc${i} a fresh commit ${'words '.repeat(6)}`)];
  const order = [block, ...busyFlight, ...openWork, ...fresh].join('\n');
  const orderFit = fitOrientation(order, { budget: bytes(order) - 400, pointer: longPointer });
  ok('this project\'s In-flight rows outlast the open-work and fresh-commit lists (KIT-T2039)', busyFlight.every((l) => orderFit.text.includes(l)) && orderFit.demoted.some((h) => h.startsWith('--- Open work')));
  const hopeless = fitOrientation(order, { budget: bytes(block) + 100, pointer: longPointer });
  ok('a text that overflows even with the In-flight rows cut keeps them whole: the cut would buy nothing', busyFlight.every((l) => hopeless.text.includes(l)));
  const buys = fitOrientation([block, ...busyFlight, ...guide].join('\n'), { budget: bytes([block, ...busyFlight, guide[0], `  … (+12 lines)${longPointer}`].join('\n')) - 50, pointer: longPointer });
  ok('negative control: when cutting the In-flight rows makes the text fit, they are cut', !busyFlight.slice(1).every((l) => buys.text.includes(l)));

  const repo = adopted(false);
  mkdirSync(join(repo, '.ai', 'tickets'), { recursive: true });
  const rows = [];
  for (let i = 1; i <= ROWS; i += 1) {
    const id = `T-${String(i).padStart(3, '0')}`;
    writeFileSync(join(repo, '.ai', 'tickets', `${id}-work.md`), `---\nid: ${id}\ntitle: open work number ${i} with a title that runs on for a while\nstatus: doing\n---\n\n## Notes\n\n### Handoff agent-${i}\n- Jobs: j-${i} (landed)\n- State: the worker stopped after step ${i} with the lane host half wired\n- Next: finish step ${i + 1} and re-check the lane host output against the baseline\n- Files: crates/lanes/src/host_${i}.rs\n\n## History\n`);
    rows.push({ ts: new Date().toISOString(), id: `agent-${i}`, status: 'done', scope: 'p:implementer', tickets: [id] });
  }
  rows.push({ ts: new Date().toISOString(), id: 'live01', status: 'in-flight', task: 'fix 3 sim regressions', scope: 'general-purpose', model: 'opus' });
  writeFileSync(join(repo, '.ai', 'agents.jsonl'), `${rows.map((r) => JSON.stringify(r)).join('\n')}\n`);
  git(['add', '-A'], repo);
  const tasks = tmpDir('kit-tasks-');
  const shellDir = join(tasks, projectSlug(git(['rev-parse', '--show-toplevel'], repo).trim()), 'sess-1', 'tasks');
  mkdirSync(shellDir, { recursive: true });
  writeFileSync(join(shellDir, 'bhung0001.output'), 'compiling...\n');
  const shellAge = (Date.now() - ORPHAN_SHELL_AGE_MIN * MS_PER_MIN) / MS_PER_S;
  utimesSync(join(shellDir, 'bhung0001.output'), shellAge, shellAge);
  const r = hook('orient.mjs', {}, repo, { [RULES_APART_ENV]: '1', CLAUDE_KIT_TASKS_BASE: tasks });
  ok(`real orient with ${ROWS} finished runs prints at most ${ORIENT_BUDGET_BYTES} bytes (${bytes(r.out)} bytes)`, bytes(r.out) <= ORIENT_BUDGET_BYTES);
  ok('real orient leaves the rules block to its own message (KIT-D201)', !r.out.includes(block.split('\n')[0]));
  ok('real orient over budget keeps its In-flight row and its ORPHAN shell row', /… \(\+\d+ lines\)/.test(r.out) && /live01  in-flight .*fix 3 sim regressions/.test(r.out) && /ORPHAN bhung0001 \d+m/.test(r.out));
  ok('real orient names the finished-runs list as a count and `q open`', /OPEN, awaiting a bill of work[^\n]*\n(?:[^\n]*\n)*?\s+… \(\+\d+ lines\) — `q open`/.test(r.out));
  ok('real orient still carries the cost line last', /context: orient \d+/.test(r.out.trim().split('\n').pop()));
} finally {
  cleanup();
}
done();
