// asked-scan — finds what the maintainer wrote in a session's transcript and records its questions (KIT-T1821). The prompt hook
// sees the message that starts a turn; a message typed while a turn runs reaches the transcript as a `queued_command`
// attachment of origin `human` and no prompt hook runs for it, so the transcript is read for new bytes at tool calls and at Stop.
//
//   humanMessages(entries)                 -> [{ text, at }]  what the maintainer wrote: plain user messages and human
//                                              queued messages; never tool results, task notices, agent reports, hook text.
//                                              A block the harness wraps (another session's message, a hand-back, a notice,
//                                              a reminder) is cut from the text; an entry whose origin is not human is skipped.
//   captureMessages(dir, { project, session, messages, source }) -> the records newly made, one per question sentence
//   scanTranscript(dir, { file, session, project, now? }) -> the records newly made from the bytes written since the last scan
//   skipToEnd(dir, session, file)          -> the next scan starts at the transcript's current end
//   scanOrSkip(dir, { file, session, project }) -> scanTranscript, except that a session never scanned skips to the end
//
// A session's first scan reads only the last FIRST_WINDOW_BYTES and only messages from the last FIRST_WINDOW_MS (10 minutes).
// A message that shows twice (a queued message is also a user entry) is one record: the store keys on session and words.

import { closeSync, mkdirSync, openSync, readFileSync, readSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { questionsIn } from './asked-detect.mjs';
import { addQuestion } from './asked-store.mjs';
import { harnessText } from './turn-text.mjs';

const FIRST_WINDOW_BYTES = 512 * 1024;
const FIRST_WINDOW_MS = 10 * 60 * 1000;
const SYSTEM_TEXT = /^\s*(?:<command-\w+|<bash-\w+|\[Request interrupted)/i;
const WRAPPERS = ['cross-session-message', 'agent-message', 'teammate-message', 'channel', 'task-notification', 'system-reminder', 'local-command-stdout', 'local-command-caveat', 'user-prompt-submit-hook'];
const WRAPPED = new RegExp(`(^|\\n)[ \\t]*<(${WRAPPERS.join('|')})\\b[^>\\n]*>[\\s\\S]*?(?:</\\2>|$)`, 'gi');
const HUMAN = 'human';
const STATE_DIR = 'scan-state';

const textOf = (content) => {
  if (typeof content === 'string') return content;
  if (!Array.isArray(content)) return '';
  return content.filter((b) => b && b.type === 'text' && typeof b.text === 'string').map((b) => b.text).join('\n');
};
const isToolResult = (content) => Array.isArray(content) && content.some((b) => b && b.type === 'tool_result');
const wrote = (text) => Boolean(text) && !harnessText(text) && !SYSTEM_TEXT.test(text);
const ownWords = (text) => String(text).replace(WRAPPED, '$1').trim();
const fromElsewhere = (e) => Boolean(e.origin?.kind) && e.origin.kind !== HUMAN;

export function humanMessages(entries) {
  const out = [];
  for (const e of entries) {
    if (e?.type === 'user' && !e.isMeta && !e.isCompactSummary && !e.isSidechain && !fromElsewhere(e) && !isToolResult(e.message?.content)) {
      const text = ownWords(textOf(e.message?.content));
      if (wrote(text)) out.push({ text, at: e.timestamp });
    } else if (e?.type === 'attachment' && e.attachment?.type === 'queued_command' && e.attachment.origin?.kind === HUMAN) {
      const text = ownWords(e.attachment.prompt || '');
      if (wrote(text)) out.push({ text, at: e.attachment.timestamp || e.timestamp });
    }
  }
  return out;
}

const validIso = (at) => { const t = Date.parse(at); return Number.isFinite(t) ? new Date(t).toISOString() : undefined; };

export function captureMessages(dir, { project, session, messages, source = 'prompt' }) {
  const made = [];
  for (const m of messages) {
    for (const words of questionsIn(m.text)) {
      const record = addQuestion(dir, { project, session, words, message: m.text, at: validIso(m.at), source });
      if (record) made.push(record);
    }
  }
  return made;
}

const statePath = (dir, session) => join(dir, STATE_DIR, `${String(session).replace(/[^\w.-]/g, '_')}.json`);

function readOffset(dir, session) {
  try { return JSON.parse(readFileSync(statePath(dir, session), 'utf8')).offset; } catch { return undefined; }
}

function writeOffset(dir, session, offset) {
  mkdirSync(join(dir, STATE_DIR), { recursive: true });
  writeFileSync(statePath(dir, session), JSON.stringify({ offset }));
}

function readFrom(file, start, size) {
  const buffer = Buffer.alloc(size - start);
  const fd = openSync(file, 'r');
  try { readSync(fd, buffer, 0, buffer.length, start); } finally { closeSync(fd); }
  return buffer;
}

export function skipToEnd(dir, session, file) {
  try { writeOffset(dir, session, statSync(file).size); } catch { /* the next scan reads its first window */ }
}

// At a prompt: read what a running turn left unread; a session never scanned starts at the end, its history is not recorded.
export function scanOrSkip(dir, { file, session, project, now }) {
  if (readOffset(dir, session) === undefined) { skipToEnd(dir, session, file); return []; }
  return scanTranscript(dir, { file, session, project, now });
}

export function scanTranscript(dir, { file, session, project, now = Date.now() }) {
  let size;
  try { size = statSync(file).size; } catch { return []; }
  const saved = readOffset(dir, session);
  const first = saved === undefined;
  let start = first ? Math.max(0, size - FIRST_WINDOW_BYTES) : saved;
  if (start > size) start = 0;
  const bytes = readFrom(file, start, size);
  const end = bytes.lastIndexOf(0x0a) + 1;
  const entries = bytes.subarray(0, end).toString('utf8').split('\n').filter(Boolean).flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
  writeOffset(dir, session, start + end);
  const messages = humanMessages(entries).filter((m) => !first || now - Date.parse(m.at) <= FIRST_WINDOW_MS);
  return captureMessages(dir, { project, session, messages, source: 'transcript' });
}
