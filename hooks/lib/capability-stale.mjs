// capability-stale — the dispatch-guard check `capability-table-stale` (KIT-T339, KIT-T1089).
// A table older than dispatch.refresh_days, or behind a newer known model, blocks every dispatch except the
// reassessment that repairs it: a `[job: research]` brief carrying `[model-refresh: <date>]` that names
// research/models-capability-<date>.md and declares [paths:] only where the refresh writes. Two days before the
// block (STALE_WARN_LEAD_DAYS) a dispatch passes with a reminder, printed once per session. Every message prints the
// tags for today's local date and the steps that clear the block, in order.
//
//   staleBlock({ root, input, prompt, footer, now })   -> block message | null
//   staleWarning({ sessionId, root, now })             -> reminder text the first time this session sees a near-stale table, else null
//   refreshDispatch({ root, input, prompt })           -> is this dispatch the exempt reassessment
//   refreshSteps(date)                                 -> the lines that clear the block: paste-ready tags, then the steps in order
//   staleState(status) -> 'stale' | 'near' | null;  blockDay(status) -> the local date dispatches stop
//   staleNotice(state, status, now) -> { forChris, forSession }: the prompt notice (capability-stale-notice.mjs)
//
// Fails open: any error is "no block, no warning".

import { join } from 'node:path';
import { capabilityStatus } from '../../scripts/model-lineup.mjs';
import { ladderRoot } from '../../scripts/dispatch-ladder.mjs';
import { localDate } from '../../scripts/local-date.mjs';
import { dispatchJob } from '../dispatch-job.mjs';
import { declaredPaths } from '../dispatch-broker.mjs';
import { TOKENS, modelRefreshForm } from './gate-tokens.mjs';
import { REFRESH_PATHS_TAG, refreshPathAllowed } from './model-refresh-paths.mjs';
import { readTurnState, writeTurnState } from './turn-state.mjs';

export const STALE_TABLE_CHECK = 'capability-table-stale';
export const REFRESH_JOB = 'research';
export const STALE_WARN_LEAD_DAYS = 2;
const WARNED_SLOT = 'capability-stale-warned';
const MS_PER_DAY = 24 * 60 * 60 * 1000;

export const refreshNote = (date) => `research/models-capability-${date}.md`;

export function refreshDispatch({ root, input, prompt }) {
  const tag = TOKENS.modelRefresh.pattern.exec(String(prompt || ''));
  if (!tag || dispatchJob(root, input) !== REFRESH_JOB) return false;
  if (!String(prompt).includes(refreshNote(tag[1]))) return false;
  const paths = declaredPaths(prompt, ladderRoot());
  return !!paths && paths.every(refreshPathAllowed);
}

export function staleState(status) {
  if (status.stale) return 'stale';
  return status.ageDays !== null && status.ageDays >= status.refreshDays - STALE_WARN_LEAD_DAYS ? 'near' : null;
}

/** The local date of the first day a row of this age blocks (its age passes refreshDays), or '' with no evidence date. */
export function blockDay(status) {
  const asOf = Date.parse(status.asOf);
  return Number.isFinite(asOf) ? localDate(new Date(asOf + (status.refreshDays + 1) * MS_PER_DAY)) : '';
}

export function refreshSteps(date) {
  const script = (name) => `node ${join(ladderRoot(), 'scripts', name)}`;
  return [
    `To clear it, in this order (today's local date is ${date}):`,
    `  1. Dispatch the reassessment agent with these tags: [job: ${REFRESH_JOB}] ${modelRefreshForm(date)} ${REFRESH_PATHS_TAG}`,
    `     and a brief that names ${refreshNote(date)}. The tag date must equal the date in that file name; every [paths:]`,
    '     entry must begin with research/ or .ai/decisions/ (with the slash: a bare .ai/decisions fails) or be .ai/config.yml or .ai/model-lineup.json.',
    `  2. The agent writes ${refreshNote(date)} first: a table with Job and Basis columns, one graded row per job.`,
    `  3. Then, on the same local date: ${script('model-refresh.mjs')} (it refuses to run until that note exists).`,
    `  4. Re-date the rows the evidence confirms: ${script('job-capability.mjs')} redate ${date} <job,job|all>`,
    '  5. If a newer model landed, accept the proposed decision in .ai/decisions/ and move dispatch.aliases in .ai/config.yml.',
    'The reassessment is the only dispatch this check lets through; like any work it needs the maintainer\'s signed bill of work.',
  ];
}

/** The prompt notice for a table in `state` ('near' | 'stale'): a plain line for the maintainer, and that line plus the steps for the session. */
export function staleNotice(state, status, now = new Date()) {
  const forChris = state === 'stale'
    ? 'Model table out of date: every agent dispatch is refused until the weekly model reassessment runs. It needs a signed bill of work; sign it to unblock agents.'
    : `Model table due: from ${blockDay(status)} every agent dispatch is refused until the weekly model reassessment runs (table ${status.ageDays} days old, limit ${status.refreshDays}). It needs a signed bill of work; sign it before then.`;
  return { forChris, forSession: [`capability table: ${forChris}`, ...refreshSteps(localDate(now))].join('\n') };
}

export function staleBlock({ root, input, prompt, footer, now = new Date() }) {
  let status;
  try {
    status = capabilityStatus();
    if (!status.stale || refreshDispatch({ root, input, prompt })) return null;
  } catch {
    return null;
  }
  return [
    'BLOCKED: the model capability table is stale (KIT-T339).',
    ...status.reasons.map((r) => `  - ${r}`),
    '',
    'Dispatch routes by cost and capability per model; a stale table routes by guesswork.',
    ...refreshSteps(localDate(now)),
    '',
    footer,
  ].join('\n');
}

export function staleWarning({ sessionId = '', root, now = new Date() }) {
  try {
    const status = capabilityStatus();
    if (staleState(status) !== 'near') return null;
    const warned = readTurnState(root, WARNED_SLOT) || {};
    const key = sessionId || 'unknown';
    if (warned[key]) return null;
    writeTurnState(root, { ...warned, [key]: Date.now() }, WARNED_SLOT);
    return [
      `capability table: WARNING: row "${status.oldestJob}" evidence ${status.asOf} is ${status.ageDays} days old; from ${blockDay(status)} every dispatch is blocked (period ${status.refreshDays} days, KIT-T339).`,
      ...refreshSteps(localDate(now)),
    ].join('\n');
  } catch {
    return null;
  }
}
