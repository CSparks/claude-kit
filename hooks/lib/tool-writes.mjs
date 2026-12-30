// The ACCEPTED-WRITES ledger (KIT-T888): a file an Edit or Write tool of any session wrote, with the hash of its content
// as the tool left it. Shell-call attribution (hand-write-detect, shell-writes) exempts a changed file only while the
// file on disk still hashes to a ledger entry made after the call began, so a shell call that rewrote the file after
// the tool did, or that merely names a path, still owns it.
//
// Two sources fill it. The PostToolUse recorder reads the hash off the landed file: a confirmed entry. pre-write also
// records the hash of the content the tool is about to leave (KIT-T949), only once every blocking check has passed:
// a session started before the recorder was wired never runs it, and the kit's writers are such sessions. A
// prediction is unconfirmed, so it gets no timing slack, and it proves nothing unless the file lands with exactly that
// content, so a write that was refused, or that a shell call changed afterwards, matches no entry. An entry names the
// writer (session and agent) and never exempts that writer's own shell call.
//
// Machine-local turn state shared by every session of the checkout, an append-only ledger read capped
// (tool-write-ledger.mjs); every path fails open (a lost entry costs a missing exemption, never a missed hand write).
//
//   writerId(session, agent)                                         -> the identity an entry carries ('' when unknown)
//   writerSession(writer), writerAgent(writer), isMainThread(writer) -> its parts; the main thread is a session with no agent
//   sameWriterId(a, b)                                               -> one writer: a subagent by agent id alone (its session id can change mid-life), the main thread by session
//   recordToolWrite(root, rel, hash, now, writer)                    -> add a confirmed entry
//   recordPredictedWrite(root, rel, file, toolInput, writer, now)    -> add the unconfirmed entries for the content `toolInput` leaves
//   toolWriteProves(root, rel, sinceMs, currentHash, byWriter, { ownConfirmed }) -> true when another writer's tool (or, with ownConfirmed, `byWriter`'s confirmed one) left `currentHash` (one hash or a list) in `rel` since `sinceMs`
//   holdsLastToolWrite(root, rel)                                    -> true when the file holds its latest confirmed tool write's content
//   lastSaveWasToolWrite(root, rel)                                  -> true when it holds that content and was not saved since the record
//   holdsInput(file, toolInput)                                      -> true when the file's text holds what the tool was told to write
//   contentHashVariants(root, rel)                                   -> the file's hash as is, with LF and with CRLF endings (git rewrites endings on a stash pop)
//   stagedRenames(root)                                              -> Map of destination -> source for the renames git stages
//   movedWrite(root, rel, session)                                   -> true when git stages `rel` as the rename of a path whose confirmed entry holds exactly the staged content
//   cleanWriters(root, rel, currentHash)                             -> writers whose predicted write left `currentHash` and started from committed or their own clean-based text
//   predictedHashes(current, toolInput)                             -> hashes of the content an Edit or Write leaves ([] when unknown)

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { gitTry } from './exec.mjs';
import { appendToolWriteEntries, toolWriteEntries } from './tool-write-ledger.mjs';

const HASH_MAX_BYTES = 1 << 20;
const CONFIRMED_SLACK_MS = 5000;
// How far a file's time may lead the record of its own save: the two clocks tick apart by a few milliseconds.
const SAVE_CLOCK_SLACK_MS = 100;

export const hashOf = (data) => createHash('sha1').update(data).digest('hex');
const toLf = (s) => s.replace(/\r\n/g, '\n');
const toCrlf = (s) => toLf(s).replace(/\n/g, '\r\n');

export const writerId = (session, agent) => (session ? `${session}|${agent || ''}` : '');
export const writerSession = (writer) => String(writer || '').split('|')[0];
export const writerAgent = (writer) => String(writer || '').split('|')[1] || '';
export const isMainThread = (writer) => Boolean(writerSession(writer)) && !writerAgent(writer);
export const sameWriterId = (a, b) => (writerAgent(a) || writerAgent(b) ? writerAgent(a) === writerAgent(b) : a === b);

const addEntries = (root, hashes, rel, now, writer, confirmed, clean = false) => {
  appendToolWriteEntries(root, hashes.map((h) => ({ p: rel, h, ts: now, w: writer, c: confirmed, ...(clean ? { k: true } : {}) })));
};

// `foreign` marks a record of a file that no longer held what its tool was told to write when it was recorded.
export function recordToolWrite(root, rel, hash, now = Date.now(), writer = '', { foreign = false } = {}) {
  if (rel && hash) appendToolWriteEntries(root, [{ p: rel, h: hash, ts: now, w: writer, c: true, ...(foreign ? { f: true } : {}) }]);
}

/** True when the text of `file` still holds what the tool was told to write: a Write's content, or an Edit's new_string. */
export function holdsInput(file, toolInput) {
  const ti = toolInput || {};
  try {
    const text = toLf(readFileSync(file, 'utf8'));
    return typeof ti.content === 'string' ? text === toLf(ti.content) : text.includes(toLf(ti.new_string ?? ''));
  } catch {
    return false;
  }
}

// The text an Edit leaves, by index surgery so a `$&` in the replacement stays literal; null when old_string is absent.
function editedText(current, ti) {
  const oldStr = toLf(ti.old_string);
  const newStr = toLf(ti.new_string ?? '');
  const lf = toLf(current);
  const at = lf.indexOf(oldStr);
  if (at === -1) return null;
  return ti.replace_all ? lf.split(oldStr).join(newStr) : lf.slice(0, at) + newStr + lf.slice(at + oldStr.length);
}

export function predictedHashes(current, toolInput) {
  const ti = toolInput || {};
  if (typeof ti.content === 'string') return [hashOf(ti.content)];
  if (typeof ti.old_string !== 'string' || typeof current !== 'string') return [];
  const text = editedText(current, ti);
  if (text === null) return [];
  return [...new Set([hashOf(text), ...(current.includes('\r\n') ? [hashOf(toCrlf(text))] : [])])];
}

const committedAndClean = (root, rel) => gitTry(['ls-files', '--error-unmatch', '--', rel], root).ok
  && gitTry(['diff', '--quiet', 'HEAD', '--', rel], root).ok;

// Did the edit start from content no other session's uncommitted work is in: the committed text, or the text this
// session's own earlier clean-based write left?
const startsClean = (root, rel, currentHash, session) => committedAndClean(root, rel)
  || toolWriteEntries(root, rel).some((e) => e.h === currentHash && e.k === true && writerSession(e.w) === session);

export function recordPredictedWrite(root, rel, file, toolInput, writer = '', now = Date.now()) {
  try {
    if (!rel || !file) return;
    const isWrite = typeof (toolInput || {}).content === 'string';
    const bytes = isWrite || statSync(file).size > HASH_MAX_BYTES ? undefined : readFileSync(file);
    const hashes = predictedHashes(bytes === undefined ? undefined : bytes.toString('utf8'), toolInput);
    if (!hashes.length) return;
    const clean = isWrite || startsClean(root, rel, hashOf(bytes), writerSession(writer));
    addEntries(root, hashes, rel, now, writer, false, clean);
  } catch {
    /* an unreadable or new file has no prediction */
  }
}

/** The writers whose clean-based predicted write left exactly `currentHash` in `rel` (a Write, or an Edit on committed text). */
export const cleanWriters = (root, rel, currentHash) => toolWriteEntries(root, rel)
  .filter((e) => e.h === currentHash && e.k === true).map((e) => e.w);

/** Map of destination -> source for every rename git's staged rename detection reports; empty when it reports none. */
export function stagedRenames(root) {
  const renames = new Map();
  const listing = gitTry(['diff', '--cached', '-M', '--name-status', '-z'], root);
  if (!listing.ok) return renames;
  const parts = listing.out.split('\0');
  for (let i = 0; i < parts.length; i++) {
    const status = parts[i];
    if (/^[RC]/.test(status)) {
      if (status.startsWith('R')) renames.set(parts[i + 2], parts[i + 1]);
      i += 2;
    } else {
      i += 1;
    }
  }
  return renames;
}

/**
 * True when git reports `rel` as the staged rename of a path whose CONFIRMED ledger entry says a tool of `session` left
 * exactly the staged content there: the session wrote the file and moved it with git mv, so it is still the session's work
 * (KIT-T1134). One rename names one destination; an empty file, an unconfirmed prediction and a staged blob the tool did
 * not leave credit nothing.
 */
export function movedWrite(root, rel, session) {
  try {
    const from = session ? stagedRenames(root).get(rel) : '';
    if (!from) return false;
    const staged = execFileSync('git', ['-C', root, 'cat-file', 'blob', `:${rel}`], { maxBuffer: HASH_MAX_BYTES, stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true });
    if (!staged.length) return false;
    const hash = hashOf(staged);
    return toolWriteEntries(root, from).some((e) => e.c === true && e.h === hash && writerSession(e.w) === session);
  } catch {
    return false;
  }
}

/**
 * True when a tool of a writer other than `byWriter` wrote `rel` at or after `sinceMs` and `currentHash` is what it left.
 * With `ownConfirmed`, `byWriter`'s own CONFIRMED entry counts too: the tool landed the file, as an Edit issued in
 * parallel with a shell call does (KIT-T1212); the delete rule keeps the strict reading, where another writer's entry blocks.
 */
export function toolWriteProves(root, rel, sinceMs, currentHash, byWriter = '', { ownConfirmed = false } = {}) {
  const hashes = [currentHash].flat().filter(Boolean);
  if (!hashes.length) return false;
  const entries = toolWriteEntries(root, rel);
  // A record both its tool's input and its writer's prediction disagree with is of something else's write (KIT-T2252).
  const disproven = (e) => e.f === true && contradictsPrediction(entries, e);
  return entries.some((e) => hashes.includes(e.h) && !(byWriter && sameWriterId(e.w, byWriter) && !(ownConfirmed && e.c === true))
    && (e.ts || 0) >= sinceMs - (e.c ? CONFIRMED_SLACK_MS : 0) && !disproven(e));
}

/**
 * True when `rel` holds exactly the content its latest CONFIRMED Edit or Write left (any writer; as is, LF or CRLF): bytes
 * pre-write judged, so whatever put them back (a stash pop, another writer's restore during this call) authored nothing
 * (KIT-T1736, KIT-T1737). An older recorded write's content does not count.
 */
export function holdsLastToolWrite(root, rel) {
  const confirmed = toolWriteEntries(root, rel).filter((e) => e.c === true);
  if (!confirmed.length) return false;
  const lastTs = Math.max(...confirmed.map((e) => e.ts || 0));
  const last = new Set(confirmed.filter((e) => (e.ts || 0) === lastTs).map((e) => e.h));
  return contentHashVariants(root, rel).some((h) => last.has(h));
}

// The recorder hashes the file as it finds it. When the recording writer's pre-write predicted other content for this
// save (the predictions since its previous record), something else wrote the file and the record is not of its save.
function contradictsPrediction(entries, record) {
  const own = entries.filter((e) => sameWriterId(e.w, record.w) && (e.ts || 0) <= record.ts);
  const previous = Math.max(0, ...own.filter((e) => e.c === true && e.ts < record.ts).map((e) => e.ts));
  const predicted = own.filter((e) => e.c !== true && e.ts > previous);
  return predicted.length > 0 && !predicted.some((e) => e.h === record.h);
}

/**
 * True when the last save of `rel` is a recorded Edit or Write of any writer: it holds the latest confirmed tool write's
 * content, that content is what the writer's pre-write predicted (when it predicted), and it has not been saved since the
 * record was made. No shell call is charged for such a file (KIT-T2212).
 */
export function lastSaveWasToolWrite(root, rel) {
  if (!holdsLastToolWrite(root, rel)) return false;
  try {
    const entries = toolWriteEntries(root, rel);
    const record = entries.filter((e) => e.c === true).reduce((last, e) => ((e.ts || 0) >= (last.ts || 0) ? e : last));
    if (record.f || contradictsPrediction(entries, record)) return false;
    return statSync(join(root, rel)).mtimeMs <= (record.ts || 0) + SAVE_CLOCK_SLACK_MS;
  } catch {
    return false;
  }
}

/**
 * The hashes one file's text can carry on disk: its bytes as they are, with LF endings and with CRLF endings. Git rewrites line
 * endings when it puts a file back (`core.autocrlf`, `eol`), so a stash pop leaves the tool's text under another byte hash.
 * [] when the file is missing or too large to hash.
 */
export function contentHashVariants(root, rel) {
  try {
    const file = join(root, rel);
    if (statSync(file).size > HASH_MAX_BYTES) return [];
    const bytes = readFileSync(file);
    const text = bytes.toString('utf8');
    return [...new Set([hashOf(bytes), hashOf(toLf(text)), hashOf(toCrlf(text))])];
  } catch {
    return [];
  }
}
