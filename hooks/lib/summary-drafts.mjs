// summary-drafts — the summary of a questionnaire draft that passed `q gates question --draft` (KIT-T1875), kept so the live
// call shows it to the maintainer above the dialog (question-gates.mjs, a systemMessage), whatever Claude Code stores of the
// prose written above the call: it may keep only a short narration copy, and he sees only that (KIT-T1747).
// One file per questionnaire in a folder only this user can write (lib/private-dir.mjs), so no other local user can plant
// the text shown to him; an entry older than SUMMARY_TTL_MS is ignored and removed on the next write.
//
//   questionsKey(questions)                  -> the fingerprint of a questionnaire: every question line and option label, in order
//   recordSummary(questions, summary, now?)  -> keeps the summary for that questionnaire; false when no safe folder exists
//   draftSummary(questions, now?)            -> the kept summary for it within the TTL, '' when none
//   summaryShownAsText(summary, blocks)      -> true when a text block of the turn already carries the summary's opening words
//   summaryMessage(summary)                  -> the text the maintainer sees above the dialog: SUMMARY_PREFIX, then the summary
//   shownNote(summary)                       -> the line that tells the session the summary was shown

import { createHash } from 'node:crypto';
import { readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { privateDir, readPrivate, writeReplacing } from './private-dir.mjs';

export const SUMMARY_TTL_MS = 60 * 60 * 1000;
const FOLDER = 'question-summaries';
const OPENING_WORDS = 10;
const ENTRY = /^[0-9a-f]{64}\.json$/;

const norm = (text) => String(text || '').toLowerCase().replace(/\s+/g, ' ').trim();

export const questionsKey = (questions) => (Array.isArray(questions) ? questions : [])
  .map((q) => [q?.question, ...(Array.isArray(q?.options) ? q.options.map((o) => o?.label) : [])].map(norm).join('|'))
  .join('||');

const entryName = (questions) => `${createHash('sha256').update(questionsKey(questions)).digest('hex')}.json`;

function readEntry(file, now) {
  try {
    const entry = JSON.parse(readPrivate(file) || 'null');
    return entry && now - (entry.at || 0) < SUMMARY_TTL_MS ? entry : null;
  } catch {
    return null;
  }
}

function pruneStale(dir, now) {
  for (const name of readdirSync(dir).filter((n) => ENTRY.test(n))) if (!readEntry(join(dir, name), now)) rmSync(join(dir, name), { force: true });
}

export function recordSummary(questions, summary, now = Date.now()) {
  const dir = privateDir(FOLDER);
  if (!dir) return false;
  try { pruneStale(dir, now); } catch { /* pruning is housekeeping */ }
  return writeReplacing(dir, entryName(questions), JSON.stringify({ at: now, summary: String(summary || '').trim() }));
}

export function draftSummary(questions, now = Date.now()) {
  const dir = privateDir(FOLDER);
  return dir ? readEntry(join(dir, entryName(questions)), now)?.summary || '' : '';
}

/** Whether a private folder exists to keep summaries in; without one no summary can be kept and none is demanded. */
export const summaryStoreAvailable = () => Boolean(privateDir(FOLDER));

export function summaryShownAsText(summary, blocks = []) {
  const opening = norm(String(summary || '').split(/\s+/).slice(0, OPENING_WORDS).join(' '));
  return Boolean(opening) && blocks.some((b) => b.kind === 'text' && norm(b.text).includes(opening));
}

export const SUMMARY_PREFIX = "Summary of the question below (Claude's dry-run draft):\n\n";
export const summaryMessage = (summary) => `${SUMMARY_PREFIX}${summary}`;
export const shownNote = (summary) => `The kept dry-run summary (${String(summary).split(/\s+/).filter(Boolean).length} words) was shown to Chris above the dialog as a hook message.`;
