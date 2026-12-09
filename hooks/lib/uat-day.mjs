// uat-day — a session never works more than one day without a UAT handoff (KIT-D184, KIT-T1785).
//
// A UAT handoff is something the maintainer can run as a user, recorded with `t uat --run "<what he runs>" --do "<what to do
// in it>"` as one line of .ai/uat-handoffs.jsonl. A screenshot, plan, test result or push is never one (the verb refuses them).
// Session work is counted per project by the Stop hook: each Stop adds the time since the previous Stop of that project, unless
// the gap is IDLE_GAP_HOURS or more (a night, a weekend, a lunch away is not work). The count restarts at each recorded
// handoff; with none recorded it starts at the first counted work. Past UAT_LIMIT_HOURS of counted work orient says so and the
// Stop hook blocks once on a closing reply that does not OPEN with how long it has been and what blocks the handoff.
// The count lives in machine-local turn state (turn-state.mjs); the handoff record lives in the project store.
//
//   recordHandoff(root, { run, doWhat }, at?) -> the record written; throws Error on a missing or non-handoff text
//   readHandoffs(root) / lastHandoff(root)    -> [{ at, run, do }] oldest first / the newest or null
//   noteActivity(root, nowMs)                 -> adds the work since the previous Stop (never writes under a gate dry run)
//   uatStatus(root, nowMs)                    -> { last, workMs, hours, over } | null when there is no record and no work
//   orientLine(root, nowMs)                   -> the orient line, '' when there is nothing to say
//   dueLine(root, nowMs)                      -> the mid-session notice from UAT_WARN_HOURS before the limit, '' before that
//   openingOk(reply)                          -> the reply opens with a duration and a blocker, in its first OPEN_CHARS
//   stopCheck(root, { reply, stopActive, nowMs }) -> the block text, '' when the check passes or is spent

import { appendFileSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { readTurnState, writeTurnState } from './turn-state.mjs';

export const UAT_CHECK = 'uat-day';
export const UAT_LOG = join('.ai', 'uat-handoffs.jsonl');
export const UAT_LIMIT_HOURS = 24;
export const IDLE_GAP_HOURS = 3;
export const UAT_WARN_HOURS = 4;
const MS_PER_HOUR = 3600000;
const SLOT = 'uat-day';
const OPEN_CHARS = 400;
const DAY_CHARS = 10;
const NOT_A_HANDOFF = /^\s*(?:(?:the|a|an|my)\s+)?(?:\w+\s+){0,2}?(?:screenshots?|plans?|results?|pushe?s?|pushed|commits?|diffs?)\b|^\s*(?:cargo\s+(?:test|check)|tests?)\b/i;

export const RECORD_USAGE = 't uat --run "<what he runs: the app or command>" --do "<what he does in it and what he should see>"';

export const readHandoffs = (root) => {
  let text = '';
  try { text = readFileSync(join(root, UAT_LOG), 'utf8'); } catch { return []; }
  return text.split('\n').filter(Boolean).flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
};

export const lastHandoff = (root) => readHandoffs(root).pop() || null;

export function recordHandoff(root, { run = '', doWhat = '' }, at = new Date()) {
  const runText = String(run).trim();
  const doText = String(doWhat).trim();
  if (!runText || !doText) throw new Error(`a UAT handoff needs what he runs and what to do in it: ${RECORD_USAGE}`);
  if (NOT_A_HANDOFF.test(runText)) throw new Error(`"${runText}" is not a handoff: a screenshot, plan, test result or push is never one. Name the app or command he starts: ${RECORD_USAGE}`);
  const record = { at: at.toISOString(), run: runText, do: doText };
  const file = join(root, UAT_LOG);
  mkdirSync(dirname(file), { recursive: true });
  appendFileSync(file, `${JSON.stringify(record)}\n`);
  return record;
}

const alignedState = (root, last) => {
  const state = readTurnState(root, SLOT);
  return state && state.handoffAt === (last ? last.at : '') ? state : null;
};

export function noteActivity(root, nowMs) {
  const last = lastHandoff(root);
  const state = alignedState(root, last)
    || { handoffAt: last ? last.at : '', workMs: 0, firstMs: nowMs, lastBeatMs: last ? Date.parse(last.at) : nowMs };
  const gap = nowMs - state.lastBeatMs;
  const counted = gap > 0 && gap < IDLE_GAP_HOURS * MS_PER_HOUR ? gap : 0;
  writeTurnState(root, { ...state, workMs: state.workMs + counted, lastBeatMs: nowMs }, SLOT);
}

export function uatStatus(root, nowMs = Date.now()) {
  const last = lastHandoff(root);
  const state = alignedState(root, last);
  if (!last && !(state && state.workMs > 0)) return null;
  const workMs = state ? state.workMs : 0;
  return { last, workMs, hours: workMs / MS_PER_HOUR, over: workMs > UAT_LIMIT_HOURS * MS_PER_HOUR, firstMs: state ? state.firstMs : nowMs };
}

const day = (iso) => String(iso).slice(0, DAY_CHARS);
const hoursText = (s) => `${Math.round(s.hours)} h`;
const lastText = (s) => (s.last ? `last ${day(s.last.at)}: ${s.last.run}` : 'none recorded');

export function orientLine(root, nowMs = Date.now()) {
  const s = uatStatus(root, nowMs);
  if (!s) return '';
  if (!s.over) return `UAT handoff: ${lastText(s)}; ${hoursText(s)} of session work since (limit ${UAT_LIMIT_HOURS} h).`;
  return `UAT HANDOFF OVERDUE: ${hoursText(s)} of session work since the last UAT handoff (${lastText(s)}); the limit is ${UAT_LIMIT_HOURS} h. `
    + `Cut the work to the thinnest slice he can run and open the next reply with how long it has been and what blocks the handoff. Record it: ${RECORD_USAGE}`;
}

// The mid-session notice (uat-due-notice.mjs, KIT-T1875): from UAT_WARN_HOURS before the limit, so the work is cut to a
// handoff before the Stop check blocks; past the limit it is the orient line.
export function dueLine(root, nowMs = Date.now()) {
  const s = uatStatus(root, nowMs);
  if (!s || s.hours < UAT_LIMIT_HOURS - UAT_WARN_HOURS) return '';
  if (s.over) return orientLine(root, nowMs);
  return `UAT HANDOFF DUE: ${hoursText(s)} of session work since the last UAT handoff (${lastText(s)}); at ${UAT_LIMIT_HOURS} h the Stop check blocks. `
    + `Steer the work now to the thinnest slice he can run, launch-check it, and record it: ${RECORD_USAGE}`;
}

const DURATION = /\b\d+(?:\.\d+)?\s*(?:h|hrs?|hours?|days?|d)\b|\b(?:a|one|two|three|four|five|six|seven)\s+days?\b/i;
const BLOCKER = /\b(?:blocked|blocks?|blocker|blocking|because|waiting)\b/i;

export function openingOk(reply) {
  const head = String(reply || '').trim().slice(0, OPEN_CHARS);
  return /\bUAT\b|hand-?off/i.test(head) && DURATION.test(head) && BLOCKER.test(head);
}

export function overdueBlock(s, footer = '') {
  const since = s.last ? day(s.last.at) : 'the first recorded work';
  return [
    `BLOCKED (once): UAT HANDOFF OVERDUE (KIT-D184): ${hoursText(s)} of session work since the last UAT handoff (${lastText(s)}); a session never works more than ${UAT_LIMIT_HOURS} h without one.`,
    '  This reply must OPEN with how long it has been and what blocks the handoff, e.g.',
    `  UAT handoff overdue: ${hoursText(s)} of work since the last (${since}); blocked by: <what>.`,
    `  Then move the work to the shortest path to something he can run, and record it: ${RECORD_USAGE}`,
    '  A screenshot, plan, test result or push is not a handoff.',
    ...(footer ? ['', footer] : []),
  ].join('\n');
}

export function stopCheck(root, { reply = '', stopActive = false, nowMs = Date.now(), footer = '' } = {}) {
  if (stopActive) return '';
  const s = uatStatus(root, nowMs);
  if (!s || !s.over || openingOk(reply)) return '';
  return overdueBlock(s, footer);
}
