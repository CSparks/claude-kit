// Tests for the per-job weekly reassessment (KIT-T419, KIT-D088).
// Run: node scripts/job-capability.test.mjs

import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { isGraded } from './capability-research.mjs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { jobCapabilityTable, redateRows } from './job-capability.mjs';
import { readLadder } from './dispatch-ladder.mjs';
import { refresh, localDate } from './model-refresh.mjs';
import { autoReviewDirective } from '../hooks/legacy/lib/auto-review.mjs';
import { hook, cleanup, reporter, fixtureKit, isoDaysAgo, quietHome, homeEnv, capabilityNote } from '../hooks/test-harness.mjs';

const { ok, done } = reporter('job-capability');
const fetchStub = async (url) => ({ ok: true, text: async () => (/pricing/.test(url) ? '' : '<code>claude-opus-5-5</code> <code>claude-sonnet-5-5</code>') });

try {
  const kit = fixtureKit('2026-09-01');
  const jobs = readLadder(kit).jobs;
  ok('the live table carries the wiring and ui-creative rows and no bare ui row', !!jobs.wiring && jobs['ui-creative'].family === 'opus' && jobs.wiring.family === 'sonnet' && !jobs.ui);
  ok('targeted-change is haiku with a sonnet fallback and a 100k context bound', jobs['targeted-change'].family === 'haiku' && jobs['targeted-change'].fallback === 'sonnet' && jobs['targeted-change'].context_tokens === '100000');
  ok('the refresh period is weekly', readLadder(kit).refreshDays === 7);

  const day = new Date(Date.now() + 86400000).toISOString();
  const outcomes = Array.from({ length: 3 }, () => ({ ts: day, id: 'x', job: 'design', model: 'sonnet', tokens: 2000, outcome: 'completed' }));
  const table = jobCapabilityTable({ jobs, costs: { sonnet: { inputPerMTok: 2, outputPerMTok: 10 } }, outcomes });
  ok('the table has one row per job', table.split('\n').length === 2 + Object.keys(jobs).length);
  ok('the ledger and its proposal appear on the job row', /\| design \| opus .*sonnet 3 @ 2000 .*propose downgrade/.test(table));
  ok('a job with no outcomes says so and keeps', /\| wiring \| sonnet .*\| \$2 \/ \$10 \| no outcomes \| keep \|/.test(table));

  let refusal = '';
  try { redateRows(kit, '2026-10-10', ['wiring']); } catch (e) { refusal = e.message; }
  ok('redate refuses without a capability note for that date', /cannot re-date without capability evidence/.test(refusal) && readLadder(kit).jobs.wiring.evidence === '2026-09-01');
  capabilityNote(kit, '2026-10-10', { omit: ['chore'], ungraded: ['asset'] });
  for (const id of ['chore', 'asset']) {
    let why = '';
    try { redateRows(kit, '2026-10-10', [id]); } catch (e) { why = e.message; }
    ok('redate refuses row ' + id + ' when the note omits it or grades no source', new RegExp('Basis for ' + id).test(why) && readLadder(kit).jobs[id].evidence === '2026-09-01');
  }
  ok('redate all refuses unless every row is graded', (() => { try { redateRows(kit, '2026-10-10', ['all']); return false; } catch { return true; } })());
  capabilityNote(kit, '2026-10-10');
  const touched = redateRows(kit, '2026-10-10', ['wiring', 'chore']);
  const after = readLadder(kit).jobs;
  ok('redate sets the named rows only', touched.length === 2 && after.wiring.evidence === '2026-10-10' && after.chore.evidence === '2026-10-10' && after.fix.evidence === '2026-09-01');
  capabilityNote(kit, '2026-10-11');
  ok('redate all touches every row', redateRows(kit, '2026-10-11', ['all']).length === Object.keys(after).length);

  capabilityNote(kit, localDate(new Date()));
  const r = await refresh({ kitRoot: kit, now: new Date(), fetchImpl: fetchStub, env: {} });
  ok('the research note carries the per-job capability section', /## Capability per job/.test(readFileSync(r.research, 'utf8')) && /\| wiring \|/.test(readFileSync(r.research, 'utf8')));

  const text = autoReviewDirective({ title: 'WEEKLY X', age: 9, job: 'research', brief: 'do it.', receipt: 'done' });
  ok('the review is an OPEN notice awaiting a bill of work, names the job and the exception rule, and orders no dispatch', /OPEN, awaiting a bill of work/.test(text) && !/DISPATCH NOW/.test(text) && /\[job: research\]/.test(text) && /raises only exceptions/.test(text) && /9d since/.test(text));
  ok('a never-run review reads never run', /never run/.test(autoReviewDirective({ title: 'T', age: Infinity, job: 'wiring', brief: 'b', receipt: 'r' })));

  const stale = fixtureKit(isoDaysAgo(9));
  mkdirSync(join(stale, '.ai'), { recursive: true });
  writeFileSync(join(stale, '.ai', 'model-lineup.json'), JSON.stringify({ refreshed: isoDaysAgo(9), models: ['claude-opus-5-5'] }));
  const out = hook('housekeeping.mjs', { hook_event_name: 'SessionStart' }, stale, { CLAUDE_KIT_LADDER_ROOT: stale, ...homeEnv(quietHome()) });
  ok('housekeeping prints the weekly reassessment as an OPEN notice', /WEEKLY MODEL REASSESSMENT DUE \(9d/.test(out.out) && /OPEN, awaiting a bill of work/.test(out.out) && !/DISPATCH NOW/.test(out.out) && !/MODEL REFRESH DUE/.test(out.out));
  ok('the directive orders the graded capability note before the refresh', /models-capability-<date>\.md/.test(out.out) && /Basis/.test(out.out));

  const lineupFresh = fixtureKit(isoDaysAgo(9));
  writeFileSync(join(lineupFresh, '.ai', 'model-lineup.json'), JSON.stringify({ refreshed: isoDaysAgo(0), models: ['claude-opus-5-5'] }));
  const rowsOld = hook('housekeeping.mjs', { hook_event_name: 'SessionStart' }, lineupFresh, { CLAUDE_KIT_LADDER_ROOT: lineupFresh, ...homeEnv(quietHome()) });
  ok('housekeeping fires on a stale ROW even when the lineup refresh is fresh', /WEEKLY MODEL REASSESSMENT DUE \(9d/.test(rowsOld.out));
  ok('the live research notes exist', existsSync(new URL('../research/models-2026-10-10.md', import.meta.url)));

  // A row that rests on the maintainer's quoted decision re-dates through the same path (grade M).
  const decided = fixtureKit('2026-09-01');
  const script = fileURLToPath(new URL('./job-capability.mjs', import.meta.url));
  const cli = (args) => spawnSync(process.execPath, [script, ...args], { encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_LADDER_ROOT: decided } });
  const bare = cli(['redate', '2026-10-21', 'asset']);
  ok('without a note, redate refuses and names the decide verb', bare.status === 1 && /dated M decision/.test(bare.stderr) && /job-capability\.mjs decide/.test(bare.stderr));
  const noQuote = cli(['decide', '2026-10-21', 'asset', '--by', 'Chris', '--on', '2026-10-21']);
  ok('a decision without his quoted words is refused and writes nothing', noQuote.status === 1 && /--quote/.test(noQuote.stderr) && readLadder(decided).jobs.asset.evidence === '2026-09-01');
  const noDate = cli(['decide', '2026-10-21', 'asset', '--by', 'Chris', '--quote', 'keep opus']);
  ok('a decision without its date is refused', noDate.status === 1 && /--on/.test(noDate.stderr));
  const accepted = cli(['decide', '2026-10-21', 'asset', '--by', 'Chris', '--on', '2026-10-21', '--quote', '(Recommended) Re-date asset, keep opus']);
  const note = readFileSync(join(decided, 'research', 'models-capability-2026-10-21.md'), 'utf8');
  ok('decide writes the M row with the quote and date, and re-dates only that row', accepted.status === 0 && /\| asset \| M \(Chris 2026-10-21: "\(Recommended\) Re-date asset, keep opus"\) \|/.test(note)
    && readLadder(decided).jobs.asset.evidence === '2026-10-21' && readLadder(decided).jobs.plan.evidence === '2026-09-01');
  ok('a bare M with no date is not a graded basis', !isGraded('M') && !isGraded('M (approved)') && isGraded('M (Chris 2026-10-21: "x")') && isGraded('A') && !isGraded('inference'));
} finally {
  cleanup();
}
done();
