// dispatch-ladder.test.mjs — KIT-T326 / KIT-D079 / KIT-D080: the capability table resolves from the
// kit config only; a project `dispatch:` block changes nothing and is flagged as drift (in orient);
// the table carries evidence dates and goes stale after 14 days.
// Run: node scripts/dispatch-ladder.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readLadder, resolveJob, dispatchDrift, capabilityFreshness, freshnessWarning, FRESHNESS_DAYS, KIT_ROOT } from './dispatch-ladder.mjs';
import { adopted, hook, git, cleanup, reporter, tmpDir, fixtureKit, isoDaysAgo } from '../hooks/test-harness.mjs';

const { ok, done } = reporter('dispatch-ladder');
const FORKED = 'dispatch:\n  jobs:\n    fix:\n      family: opus\n      effort: low\n  default_job:\n    "*": fix\n';
const DAY = 24 * 60 * 60 * 1000;

function withDispatch(dir) {
  writeFileSync(join(dir, '.ai', 'config.yml'), `${FORKED}\n`, { flag: 'a' });
  git(['add', '-A'], dir);
}

// A throwaway kit root whose table carries the given evidence dates.
function kitWith(dates) {
  const dir = tmpDir('kit-fresh-');
  mkdirSync(join(dir, '.ai'), { recursive: true });
  const rows = dates.map((d, i) => `    job${i}:\n      family: opus\n      evidence: ${d}\n`).join('');
  writeFileSync(join(dir, '.ai', 'config.yml'), `dispatch:\n  jobs:\n${rows}  default_job:\n    "*": job0\n`);
  return dir;
}

try {
  const before = resolveJob({ type: 'bug' });
  ok('a bug resolves to the sonnet family at high effort', before.family === 'sonnet' && before.effort === 'high');
  ok('a ticket type maps through default_job; `*` is the catch-all',
    resolveJob({ type: 'regression' }).job === 'forensic' && resolveJob({ type: 'unknown-type' }).job === 'fix');
  ok('an explicit job wins over the type', resolveJob({ type: 'bug', job: 'build' }).job === 'build');
  ok('rows name families, never model ids', Object.values(readLadder().jobs).every((j) => !/claude-/.test(`${j.family}${j.fallback || ''}`)));
  ok('the targeted-change row routes to haiku, escalates to sonnet, with local-qwen as the free lane',
    resolveJob({ job: 'targeted-change' }).family === 'haiku' && resolveJob({ job: 'targeted-change' }).fallback === 'sonnet' && readLadder().jobs['targeted-change'].alternate === 'local-qwen');
  ok('asset authoring is opus, never fable', resolveJob({ job: 'asset' }).family === 'opus');
  ok('plan is opus with no fallback (KIT-D098, KIT-D230); deep is opus and explicit-only; no row names fable', resolveJob({ job: 'plan' }).family === 'opus' && resolveJob({ job: 'plan' }).fallback === null && readLadder().jobs.plan.self_escalating === true && resolveJob({ job: 'deep' }).family === 'opus' && resolveJob({ job: 'deep' }).explicitOnly && Object.values(readLadder().jobs).every((j) => j.family !== 'fable' && j.fallback !== 'fable'));
  ok('build runs on sonnet with an opus fallback; design and forensic stay opus', resolveJob({ job: 'build' }).family === 'sonnet' && resolveJob({ job: 'build' }).fallback === 'opus' && resolveJob({ job: 'design' }).family === 'opus' && resolveJob({ job: 'forensic' }).family === 'opus');
  ok('an unknown job throws', (() => { try { resolveJob({ job: 'nope' }); return false; } catch { return true; } })());
  ok('the table has the core job set', ['chore', 'targeted-change', 'fix', 'refactor', 'build', 'asset', 'deep'].every((t) => t in readLadder().jobs));
  ok('every row carries an evidence date and a source', Object.entries(readLadder().jobs).every(([, j]) => Number.isFinite(Date.parse(j.evidence)) && j.source));
  ok('aliases map each family to its newest id; opus and sonnet are 5.6', readLadder().aliases.opus === 'claude-opus-5-6' && readLadder().aliases.sonnet === 'claude-sonnet-5-6');

  const kit = kitWith(['2026-10-01', '2026-09-01']);
  const day0 = Date.parse('2026-10-01');
  const fresh0 = capabilityFreshness(kit, day0 + 3 * DAY);
  ok('freshness reports the newest and the OLDEST evidence date, aged by the oldest', fresh0.newest === '2026-10-01' && fresh0.oldest === '2026-09-01' && fresh0.oldestJob === 'job1' && fresh0.ageDays === 33);
  const kit2 = kitWith(['2026-10-01', '2026-10-01']);
  ok('a table whose every row is within 14 days is fresh', freshnessWarning(kit2, day0 + FRESHNESS_DAYS * DAY) === null);
  ok('one stale row makes the table stale while another row is current', /stale: oldest row "job1" evidence 2026-09-01 \(30 days old/.test(freshnessWarning(kit, day0) || ''));
  ok('a table 15 days past its oldest evidence warns', /stale: oldest row "job0" evidence 2026-10-01 \(15 days old/.test(freshnessWarning(kit2, day0 + (FRESHNESS_DAYS + 1) * DAY) || ''));
  ok('a table with no evidence dates warns', /no evidence dates/.test(freshnessWarning(kitWith([]), day0) || ''));
  ok('the shipped table carries evidence dates', capabilityFreshness(KIT_ROOT) !== null);

  const proj = adopted(false);
  ok('a project without a dispatch block has no drift', dispatchDrift(proj) === null);
  withDispatch(proj);
  const after = resolveJob({ type: 'bug' });
  ok('a project dispatch block does not change the resolved job', JSON.stringify(after) === JSON.stringify(before));
  ok('the project dispatch block is flagged as drift', /ignored/.test(dispatchDrift(proj) || ''));
  ok('the kit checkout never flags itself', dispatchDrift(KIT_ROOT) === null);

  const LEGACY_REFRESH_DAYS = 9;
  const legacyKit = tmpDir('kit-legacy-');
  mkdirSync(join(legacyKit, '.ai'), { recursive: true });
  writeFileSync(join(legacyKit, '.ai', 'config.yml'), `dispatch:\n  refresh_days: ${LEGACY_REFRESH_DAYS}\n  context_ceiling_tokens: 123456   # note\n  jobs:\n`);
  ok('no context size limit: a leftover context_ceiling_tokens key is not read (KIT-D149)', !('contextCeilingTokens' in readLadder(legacyKit)));
  ok('negative control: the neighbouring refresh_days key is still read', readLadder(legacyKit).refreshDays === LEGACY_REFRESH_DAYS);

  const r = hook('orient.mjs', { hook_event_name: 'SessionStart' }, proj, { CLAUDE_KIT_LADDER_ROOT: fixtureKit(isoDaysAgo(0)) });
  ok('orient surfaces the drift warning', r.out.includes('`dispatch:` block — ignored'));
  ok('orient stays quiet about a fresh capability table', !r.out.includes('capability table is stale'));
} finally {
  cleanup();
}
done();
