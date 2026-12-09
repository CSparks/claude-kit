// asked-store — the questions the maintainer asks and the answers given, kept outside any session's scrollback (KIT-T1821).
// One append-only log of events for every project and session: `<claude home>/claude-kit-asked/events.jsonl`, a line per event,
// so concurrent sessions never rewrite one another and a changed answer is a new line, never an overwrite. Not the questions
// Claude asks the maintainer (those are questionnaires and `.ai/questions/`).
//
//   askedDir(home?)                              -> the store folder
//   addQuestion(dir, { project, session, words, message, at?, source? }) -> the record, or null when that session already has it
//   answerQuestion(dir, idOrPrefix, { text, session?, at? }) -> the record; a new answer is added after the earlier ones
//   dismissQuestion(dir, idOrPrefix, { reason, session?, at? }) -> the record; "this was not a question"
//   markSeen(dir, at?)                           -> every answer up to `at` counts as seen
//   setProject(dir, idOrPrefix, project)         -> the record, filed under the right project
//   unannounced(dir, { session, project, now? }) -> answered records that session asked (by project when the record has no session id) whose newest answer no reply has announced yet (48 h window)
//   markTold(dir, ids, { session?, at? })        -> those answers count as announced
//   readState(dir)                               -> { records, seenUpTo }; records newest first, open ones on top
//   openFor(dir, session)                        -> the open (unanswered, not dismissed) records of one session
//   questionCounts(dir)                          -> { open, answered, dismissed, total, unseen, seenUpTo }
//   summaryLine(dir, where?)                     -> one line for a session start, or '' when there is nothing to say
//   recordStatus(record)                         -> 'open' | 'answered' | 'dismissed'
//   readConfig(dir) / writeConfig(dir, patch)    -> { notify: boolean }, off until turned on

import { createHash, randomBytes } from 'node:crypto';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const DIR_NAME = 'claude-kit-asked';
const EVENTS = 'events.jsonl';
const CONFIG = 'config.json';
const MAX_WORDS = 600;
const MAX_MESSAGE = 4000;
const MAX_ANSWER = 1500;
const UNSEEN_WINDOW_MS = 48 * 60 * 60 * 1000;
const ID_RANDOM_BYTES = 2;
const KEY_CHARS = 16;

export const askedDir = (home = process.env.CLAUDE_HOME || join(homedir(), '.claude')) => join(home, DIR_NAME);

const normalized = (text) => String(text).toLowerCase().replace(/\s+/g, ' ').trim();
const keyOf = (session, words) => createHash('sha1').update(`${session}\n${normalized(words)}`).digest('hex').slice(0, KEY_CHARS);

function append(dir, event) {
  mkdirSync(dir, { recursive: true });
  appendFileSync(join(dir, EVENTS), `${JSON.stringify(event)}\n`);
}

function readEvents(dir) {
  let text;
  try { text = readFileSync(join(dir, EVENTS), 'utf8'); } catch { return []; }
  return text.split('\n').filter(Boolean).flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
}

export const recordStatus = (record) => (record.answers.length ? 'answered' : record.dismissed ? 'dismissed' : 'open');
const activity = (record) => record.answers.at(-1)?.at || record.dismissed?.at || record.asked;
const RANK = { open: 0, answered: 1, dismissed: 2 };

export function readState(dir) {
  const byId = new Map();
  let seenUpTo = '';
  for (const e of readEvents(dir)) {
    if (e.t === 'asked' && !byId.has(e.id)) byId.set(e.id, { id: e.id, asked: e.at, project: e.project, session: e.session, key: e.key, words: e.words, message: e.message, source: e.source, answers: [], dismissed: null, toldAt: '' });
    else if (e.t === 'answered') byId.get(e.id)?.answers.push({ at: e.at, by: e.session, text: e.text });
    else if (e.t === 'dismissed' && byId.has(e.id)) byId.get(e.id).dismissed = { at: e.at, reason: e.reason };
    else if (e.t === 'project' && byId.has(e.id)) byId.get(e.id).project = e.project;
    else if (e.t === 'told') for (const id of e.ids || []) { const r = byId.get(id); if (r && e.at > r.toldAt) r.toldAt = e.at; }
    else if (e.t === 'seen' && e.at > seenUpTo) seenUpTo = e.at;
  }
  const records = [...byId.values()].sort((a, b) => RANK[recordStatus(a)] - RANK[recordStatus(b)] || String(activity(b)).localeCompare(String(activity(a))));
  return { records, seenUpTo };
}

export function addQuestion(dir, { project, session, words, message, at = new Date().toISOString(), source = 'prompt' }) {
  const key = keyOf(session, words);
  if (readState(dir).records.some((r) => r.key === key)) return null;
  const id = `qa-${Date.parse(at).toString(36)}${randomBytes(ID_RANDOM_BYTES).toString('hex')}`;
  const event = { t: 'asked', id, at, project, session, key, words: String(words).slice(0, MAX_WORDS), message: String(message || words).slice(0, MAX_MESSAGE), source };
  append(dir, event);
  return readState(dir).records.find((r) => r.id === id);
}

function resolve(dir, idOrPrefix) {
  const { records } = readState(dir);
  const exact = records.find((r) => r.id === idOrPrefix);
  if (exact) return exact;
  const matches = records.filter((r) => r.id.startsWith(idOrPrefix));
  if (matches.length === 1) return matches[0];
  throw new Error(matches.length ? `"${idOrPrefix}" matches ${matches.length} questions; give more of the id` : `no question "${idOrPrefix}"; asked list shows them`);
}

export function answerQuestion(dir, idOrPrefix, { text, session = 'cli', at = new Date().toISOString() }) {
  const answer = String(text || '').trim();
  if (!answer) throw new Error('the answer is empty; write it in plain words, a few sentences');
  if (answer.length > MAX_ANSWER) throw new Error(`the answer is ${answer.length} characters; keep it to a few plain sentences (under ${MAX_ANSWER})`);
  const record = resolve(dir, idOrPrefix);
  append(dir, { t: 'answered', id: record.id, at, session, text: answer });
  return resolve(dir, record.id);
}

export function dismissQuestion(dir, idOrPrefix, { reason, session = 'cli', at = new Date().toISOString() }) {
  const record = resolve(dir, idOrPrefix);
  append(dir, { t: 'dismissed', id: record.id, at, session, reason: String(reason || 'not a question').slice(0, MAX_WORDS) });
  return resolve(dir, record.id);
}

export const markSeen = (dir, at = new Date().toISOString()) => append(dir, { t: 'seen', at });

export function setProject(dir, idOrPrefix, project) {
  const record = resolve(dir, idOrPrefix);
  append(dir, { t: 'project', id: record.id, at: new Date().toISOString(), project: String(project).trim() });
  return resolve(dir, record.id);
}

const newestAnswer = (record) => record.answers.at(-1)?.at || '';
const recent = (record, now) => now - Date.parse(newestAnswer(record)) <= UNSEEN_WINDOW_MS;

const NO_SESSION = 'nosession';
const hasSession = (record) => Boolean(record.session) && record.session !== NO_SESSION;
const askedBy = (record, { session, project }) => (hasSession(record) ? record.session === session : record.project === project);

/** Answers to the questions `session` asked (a record with no session id: its `project` asked), given after the question was recorded in a live session and not yet announced in any reply; backfilled ones were given in the conversation. */
export const unannounced = (dir, { session, project, now = Date.now() }) => readState(dir).records
  .filter((r) => askedBy(r, { session, project }) && r.source !== 'backfill' && r.answers.length && newestAnswer(r) > r.toldAt && recent(r, now))
  .sort((a, b) => newestAnswer(a).localeCompare(newestAnswer(b)));

export const markTold = (dir, ids, { session = 'cli', at = new Date().toISOString() } = {}) => append(dir, { t: 'told', ids, at, session });

export const openFor = (dir, session) => readState(dir).records.filter((r) => r.session === session && recordStatus(r) === 'open');

/** Exact counts for every view: an answer is unseen until a view of the question list marks it seen on disk. */
export function countsOf({ records, seenUpTo }) {
  const count = (status) => records.filter((r) => recordStatus(r) === status).length;
  return { open: count('open'), answered: count('answered'), dismissed: count('dismissed'), total: records.length, unseen: records.filter((r) => newestAnswer(r) > seenUpTo).length, seenUpTo };
}

export const questionCounts = (dir) => countsOf(readState(dir));

/** One line for a session start or `/standup`; `where` is the address of the question list. */
export function summaryLine(dir, where = join(dir, 'index.html')) {
  const { open, unseen } = questionCounts(dir);
  if (!open && !unseen) return '';
  const parts = [];
  if (unseen) parts.push(`${unseen} answer${unseen === 1 ? '' : 's'} to your questions not yet seen`);
  if (open) parts.push(`${open} question${open === 1 ? '' : 's'} still unanswered`);
  return `${parts.join(', ')}: open ${where}`;
}

export function readConfig(dir) {
  try { return { notify: Boolean(JSON.parse(readFileSync(join(dir, CONFIG), 'utf8')).notify) }; } catch { return { notify: false }; }
}

export function writeConfig(dir, patch) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, CONFIG), JSON.stringify({ ...readConfig(dir), ...patch }));
}
