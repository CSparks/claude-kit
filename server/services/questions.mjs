// The questions Chris asks and their answers, shaped from the asked store for the web UI's Questions section (KIT-D185).
//
//   questionsView(dir, { project?, status?, q? }) -> { records, counts, projects }
//   markViewed(dir, upTo)                          -> the counts once every answer up to `upTo` counts as seen
// status: open | answered | unseen | dismissed | all (default: everything not dismissed). Text goes out as written.

import { markSeen, questionCounts, readState, recordStatus } from '../../hooks/lib/asked-store.mjs';
import { ApiError } from '../lib/errors.mjs';
import { STATUS } from '../lib/status.mjs';

const FUTURE_SLACK_MS = 60 * 1000;
const SEARCH_MAX = 200;
const STATUSES = new Set(['open', 'answered', 'unseen', 'dismissed', 'all']);

const newest = (r) => r.answers.at(-1)?.at || '';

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

function matches(record, { project, status, q }) {
  if (project && record.project !== project) return false;
  if (!statusFits(record, status)) return false;
  if (!q) return true;
  const needle = q.toLowerCase();
  return [record.words, record.message, ...record.answers.map((a) => a.text)].some((t) => String(t).toLowerCase().includes(needle));
}

export function questionsView(dir, { project, status, q } = {}, labelOf = (folder) => folder) {
  if (status && !STATUSES.has(status)) throw new ApiError(STATUS.BAD_REQUEST, `status must be one of ${[...STATUSES].join(', ')}`, 'bad_request');
  const { records, seenUpTo } = readState(dir);
  const all = records.map((r) => shape(r, seenUpTo, labelOf));
  const projects = [...new Set(all.map((r) => r.project))].map((name) => ({ name, label: labelOf(name), total: all.filter((r) => r.project === name).length, open: all.filter((r) => r.project === name && r.status === 'open').length })).sort((a, b) => a.label.localeCompare(b.label));
  const wanted = { project, status, q: q ? String(q).slice(0, SEARCH_MAX) : '' };
  return { records: all.filter((r) => matches(r, wanted)), counts: questionCounts(dir), projects };
}

export function markViewed(dir, upTo) {
  const at = Date.parse(upTo);
  if (!Number.isFinite(at) || at > Date.now() + FUTURE_SLACK_MS) throw new ApiError(STATUS.BAD_REQUEST, 'upTo must be an ISO time that is not in the future', 'bad_request');
  markSeen(dir, new Date(at).toISOString());
  return questionCounts(dir);
}
