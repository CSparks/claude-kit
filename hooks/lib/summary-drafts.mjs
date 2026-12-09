// summary-drafts — the summary of a questionnaire draft that passed `q gates question --draft` (KIT-T1875), kept so the live
// call shows it to the maintainer above the dialog (question-gates.mjs, a systemMessage), whatever Claude Code stores of the
// prose written above the call: it may keep only a short narration copy, and he sees only that (KIT-T1747).
// Machine-local turn state; an entry older than SUMMARY_TTL_MS is ignored and pruned on the next write.
//
//   questionsKey(questions)                  -> the fingerprint of a questionnaire: every question line and option label, in order
//   recordSummary(questions, summary, now?)  -> keeps the summary for that questionnaire
//   draftSummary(questions, now?)            -> the newest kept summary for it within the TTL, '' when none
//   summaryShownAsText(summary, blocks)      -> true when a text block of the turn already carries the summary's opening words
//   summaryMessage(summary)                  -> the text the maintainer sees above the dialog

import { readTurnState, writeTurnState } from './turn-state.mjs';

export const SUMMARY_TTL_MS = 60 * 60 * 1000;
const STATE_ROOT = 'question-drafts';
const SLOT = 'summaries';
const OPENING_WORDS = 10;

const norm = (text) => String(text || '').toLowerCase().replace(/\s+/g, ' ').trim();

export const questionsKey = (questions) => (Array.isArray(questions) ? questions : [])
  .map((q) => [q?.question, ...(Array.isArray(q?.options) ? q.options.map((o) => o?.label) : [])].map(norm).join('|'))
  .join('||');

const fresh = (entries, now) => Object.fromEntries(Object.entries(entries || {}).filter(([, e]) => now - (e?.at || 0) < SUMMARY_TTL_MS));

export function recordSummary(questions, summary, now = Date.now()) {
  const entries = fresh(readTurnState(STATE_ROOT, SLOT)?.entries, now);
  entries[questionsKey(questions)] = { at: now, summary: String(summary || '').trim() };
  writeTurnState(STATE_ROOT, { entries }, SLOT);
}

export const draftSummary = (questions, now = Date.now()) => fresh(readTurnState(STATE_ROOT, SLOT)?.entries, now)[questionsKey(questions)]?.summary || '';

export function summaryShownAsText(summary, blocks = []) {
  const opening = norm(String(summary || '').split(/\s+/).slice(0, OPENING_WORDS).join(' '));
  return Boolean(opening) && blocks.some((b) => b.kind === 'text' && norm(b.text).includes(opening));
}

export const summaryMessage = (summary) => `Summary of the question below (Claude's dry-run draft):\n\n${summary}`;
