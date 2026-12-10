// The maintainer's questions and their answers, shaped from the asked store for the web UI's Questions section.
//
// project: one folder name or a list of them; none lists every project, a name no question carries lists nothing.
//   questionsView(dir, { project?, status?, q?, page?, pageSize? }, labelOf?) -> { records, total, page, pageSize, pages, counts, projects }
//   markViewed(dir, upTo)  -> the counts once every answer up to `upTo` counts as seen
// status: open | answered | unseen | dismissed | all (default: everything not dismissed). The search covers the question, the
// whole message and every answer, over all pages; `records` is one page of the matches. Text goes out as written.
// The parsed store is kept until the log changes, so a page of a few thousand questions is cut from memory.

import { statSync } from 'node:fs';
import { join } from 'node:path';
import { countsOf, markSeen, questionCounts, readState, recordStatus } from '../../hooks/lib/asked-store.mjs';
import { ApiError } from '../lib/errors.mjs';
import { STATUS } from '../lib/status.mjs';
import { projectFits, projectList } from '../lib/project-filter.mjs';

const FUTURE_SLACK_MS = 60 * 1000;
const SEARCH_MAX = 200;
export const PAGE_SIZES = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE = 25;
const STATUSES = new Set(['open', 'answered', 'unseen', 'dismissed', 'all']);

const newest = (r) => r.answers.at(-1)?.at || '';

let memo = { key: '', state: null, text: new Map() };

function stateOf(dir) {
  let key = dir;
  try {
    const s = statSync(join(dir, 'events.jsonl'));
    key = `${dir}:${s.size}:${s.mtimeMs}`;
  } catch { /* no log yet */ }
  if (memo.key !== key) {
    const state = readState(dir);
    const text = new Map(state.records.map((r) => [r.id, [r.words, r.message, ...r.answers.map((a) => a.text)].join('\n').toLowerCase()]));
    memo = { key, state, text };
  }
  return memo;
}

function shape(record, seenUpTo, labelOf) {
  return {
    id: record.id, asked: record.asked, project: record.project, projectName: labelOf(record.project), words: record.words, message: record.message,
    status: recordStatus(record), answers: record.answers, dismissed: record.dismissed, unseen: newest(record) > seenUpTo,
  };
}

function statusFits(record, status) {
  if (status === 'all') return true;
  if (status === 'unseen') return record.unseen;
  return status ? record.status === status : record.status !== 'dismissed';
}

const wholeNumber = (value, fallback) => (Number.isInteger(Number(value)) && Number(value) > 0 ? Number(value) : fallback);

export function questionsView(dir, { project, status, q, page, pageSize } = {}, labelOf = (folder) => folder) {
  if (status && !STATUSES.has(status)) throw new ApiError(STATUS.BAD_REQUEST, `status must be one of ${[...STATUSES].join(', ')}`, 'bad_request');
  const size = PAGE_SIZES.includes(Number(pageSize)) ? Number(pageSize) : DEFAULT_PAGE_SIZE;
  const { state, text } = stateOf(dir);
  const needle = q ? String(q).trim().slice(0, SEARCH_MAX).toLowerCase() : '';
  const wanted = projectList(project);
  const projects = new Map();
  const matched = [];
  for (const record of state.records) {
    const entry = projects.get(record.project) || { name: record.project, label: labelOf(record.project), total: 0, open: 0 };
    entry.total += 1;
    if (recordStatus(record) === 'open') entry.open += 1;
    projects.set(record.project, entry);
    if (!projectFits(wanted, record.project)) continue;
    const shaped = shape(record, state.seenUpTo, labelOf);
    if (statusFits(shaped, status) && (!needle || text.get(record.id).includes(needle))) matched.push(shaped);
  }
  const pages = Math.max(1, Math.ceil(matched.length / size));
  const at = Math.min(wholeNumber(page, 1), pages);
  return {
    records: matched.slice((at - 1) * size, at * size), total: matched.length, page: at, pageSize: size, pages,
    counts: countsOf(state), projects: [...projects.values()].sort((a, b) => a.label.localeCompare(b.label)),
  };
}

export function markViewed(dir, upTo) {
  const at = Date.parse(upTo);
  if (!Number.isFinite(at) || at > Date.now() + FUTURE_SLACK_MS) throw new ApiError(STATUS.BAD_REQUEST, 'upTo must be an ISO time that is not in the future', 'bad_request');
  markSeen(dir, new Date(at).toISOString());
  return questionCounts(dir);
}
