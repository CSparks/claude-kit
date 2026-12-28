// kit-bug.mjs — every kit bug and needed kit feature becomes a ticket at once (KIT-T286), from ANY
// session: the kit is everyone's business. Any tool, hook or script that notices the KIT itself
// misbehaving or lacking something files a deduped ticket labelled kit-bug (or kit-feature) in the
// kit's own store; orient lists the open ones with the order to dispatch a fix agent for each now (KIT-D145). Never throws: filing is best-effort and must not cost the caller.
//
//   fileKitBug({ shape, title, detail, project }) -> { id, created } | null
//   fileProcessFailure({ gate, sessionId, title, detail, project, recurrence? }) -> { id, created, recurred?, note }: one ticket per gate and session
//                                                    (`recurrence` = { key, text }: a known cause is a recurrence line, never a new ticket);
//                                                    each call but a recurrence is recorded so process-failure-dispatch asks for a fix agent (KIT-T1742, KIT-D183)
//   commentKitBug({ shape, text, project })       -> { id } | null: a comment on the OPEN ticket of that shape, never a new ticket
//   openKitBugs(limit)                            -> [{ id, title, status, priority, queued }] most urgent first; queued = labelled kit-queue: the kit agent owns it and no session is blamed for it
//   openKitBugFor(root, shape)                    -> { path, text } of the open ticket of that shape, or null
//   openKitBugPage(limit)                         -> { bugs, total }; a ticket `doing` and touched within 4 h is claimed by a live kit agent (any session's) and excluded
//   kitStoreRoot()                                -> the kit repo root, or null
//
// The kit store is the registry project `claude-kit` (CLAUDE_KIT_BUG_STORE overrides the root;
// unset + unregistered = nothing is filed). `shape` is the dedup key: one open ticket per shape. A test run files
// only into a store it names, by that variable or by CLAUDE_KIT_REGISTRY.

import { appendFileSync, existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readRegistry } from '../hooks/lib.mjs';
import { isGateDryRun } from '../hooks/lib/gate-dry-flag.mjs';
import { underTestRunner } from '../hooks/lib/under-test.mjs';
import { scaffoldNew, readConfig } from './t.mjs';
import { bumpAsked } from './asked-again.mjs';
import { capTitle } from './triage/cap-text.mjs';
import { stamp } from './md-body.mjs';
import { pathKey, statCached, statMarkdownFiles } from '../hooks/lib/stat-cache.mjs';
import { recordFiling } from '../hooks/lib/process-failure-filings.mjs';

const KIT_PROJECT = 'claude-kit';
const LABELS = { bug: 'kit-bug', feature: 'kit-feature' };
const ANY_LABEL = /^labels:.*kit-(?:bug|feature)/m;
const CLOSED = /^status:\s*(?:review|done|superseded)\b/m;
const QUEUED = /^labels:.*\bkit-queue\b/m;
const SHAPE_LINE = /^kit-bug-shape:\s*(.+)$/m;
const RECURRENCE_LINE = /^kit-bug-recurrence:\s*(.+)$/m;
const PRIORITY_ORDER = ['critical', 'high', 'medium', 'low'];
const TITLE_MAX = 140;
const EXAMPLE_MAX = 300; // the one-line "seen again" comment only; a ticket's Description keeps the full capture

export function kitStoreRoot() {
  const forced = process.env.CLAUDE_KIT_BUG_STORE;
  if (forced) return existsSync(join(forced, '.ai', 'config.yml')) ? forced : null;
  try {
    const dir = readRegistry().projects[KIT_PROJECT];
    return dir && existsSync(join(dir, '.ai', 'config.yml')) ? dir : null;
  } catch {
    return null;
  }
}

// The store a filing writes into. Unnamed, it is the one the machine registry gives, which a test run is refused.
export function filingStoreRoot() {
  if (underTestRunner() && !process.env.CLAUDE_KIT_BUG_STORE && !process.env.CLAUDE_KIT_REGISTRY) {
    process.stderr.write('kit-bug: nothing filed, this test run names no throwaway store. Set CLAUDE_KIT_BUG_STORE or CLAUDE_KIT_REGISTRY to a fixture.\n');
    return null;
  }
  return kitStoreRoot();
}

const markdownIn = (dir) => {
  try { return readdirSync(dir).filter((n) => n.endsWith('.md') && !n.startsWith('_') && n !== 'INDEX.md').map((n) => join(dir, n)); } catch { return []; }
};
const ticketFiles = (root) => markdownIn(join(root, '.ai', 'tickets'));

// The ticket, open, done or archived, that anchors a recurrence key: a `kit-bug-recurrence:` line in its body.
export function recurrenceTicketFor(root, key) {
  for (const p of [...ticketFiles(root), ...markdownIn(join(root, '.ai', 'tickets', 'archive'))]) {
    const text = readFileSync(p, 'utf8');
    const m = RECURRENCE_LINE.exec(text);
    if (m && m[1].trim() === key) return { path: p, text };
  }
  return null;
}

function recordRecurrence({ key, text }) {
  try {
    const root = filingStoreRoot();
    const anchor = root && !isGateDryRun() ? recurrenceTicketFor(root, key) : null;
    if (!anchor) return null;
    const line = String(text).replace(/\s+/g, ' ').trim();
    if (!anchor.text.includes(`(recurrence) ${line}`)) appendFileSync(anchor.path, `- [${stamp()}] (recurrence) ${line}\n`);
    return { id: (/^id:\s*(\S+)/m.exec(anchor.text) || [, ''])[1], created: false, recurred: true };
  } catch {
    return null;
  }
}

function shapeRow(path) {
  const text = readFileSync(path, 'utf8');
  return { shape: SHAPE_LINE.exec(text)?.[1].trim() ?? null, closed: CLOSED.test(text) };
}

export function openKitBugFor(root, shape) {
  const dir = join(root, '.ai', 'tickets');
  const files = statMarkdownFiles(dir, (n) => n.startsWith('_') || n === 'INDEX.md');
  const rows = statCached(`kit-shapes-${pathKey(dir)}`, files, shapeRow);
  const at = rows.findIndex((row) => row.shape === shape && !row.closed);
  return at < 0 ? null : { path: files[at].path, text: readFileSync(files[at].path, 'utf8') };
}

// `repeatAsk` marks a human capture: an exact shape match then also escalates the ticket (KIT-T405).
export function fileKitBug({ shape, title, detail = '', project = '', kind = 'bug', repeatAsk = false }) {
  try {
    const root = filingStoreRoot();
    if (!root || !shape || isGateDryRun()) return null;
    const full = String(detail).trim();
    const example = full.replace(/\s+/g, ' ').slice(0, EXAMPLE_MAX);
    const where = project ? ` in ${project}` : '';
    const open = openKitBugFor(root, shape);
    if (open) {
      const idm = /^id:\s*(\S+)/m.exec(open.text);
      const line = `- [${stamp()}] (comment) seen again${where}: ${example}\n`;
      if (!open.text.includes(`seen again${where}: ${example}`)) appendFileSync(open.path, line);
      if (repeatAsk) bumpAsked(open.path, shape, readConfig(root).priorities);
      return { id: idm ? idm[1] : '', created: false };
    }
    const shown = capTitle(String(title), TITLE_MAX);
    const whole = String(title).trim();
    const lead = shown !== whole && !full.startsWith(whole) ? `${whole}\n\n` : '';
    const description = `${lead}${full}\n\nkit-bug-shape: ${shape}\nfirst seen${where}. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).`;
    const { id, path } = scaffoldNew(root, kind === 'feature' ? 'feature' : 'bug', shown, { description });
    writeFileSync(path, readFileSync(path, 'utf8').replace(/^labels: \[\]$/m,`labels: [${LABELS[kind] || LABELS.bug}]`));
    return { id, created: true };
  } catch {
    return null;
  }
}

/**
 * A gate's process-failure filing: one open ticket per gate and session, every later block of that session a
 * "seen again" line on it. `note` is the sentence the gate prints, true to what happened: a new ticket, the
 * session's open ticket counted again (nothing new to dispatch), a recurrence line on the ticket that anchors
 * `recurrence.key` (open, done or archived), or nothing filed. Without such an anchor the new ticket carries the key.
 */
export function fileProcessFailure({ gate, sessionId, title, detail = '', project = '', recurrence = null }) {
  const shape = `process-failure:${gate}:${sessionId || 'nosession'}`;
  const anchored = recurrence ? `${detail}\n\nkit-bug-recurrence: ${recurrence.key}` : detail;
  const filed = (recurrence && recordRecurrence(recurrence)) || fileKitBug({ shape, title, detail: anchored, project });
  if (!isGateDryRun() && !filed?.recurred) recordFiling({ session: sessionId, gate, id: filed?.id });
  return { ...filed, note: filingNote(filed) };
}

export function filingNote(filed) {
  if (!filed) return 'Nothing was filed in the kit store.';
  if (filed.created) return `This stop is filed as a process failure in the kit store (${filed.id}).`;
  if (filed.recurred) return `This stop is a recurrence of the known process failure ${filed.id}, recorded on that ticket; nothing new was filed, so it needs no new ticket.`;
  return `This stop is counted on the session's open process-failure ticket ${filed.id}; nothing new was filed, so it needs no new ticket and no new dispatch.`;
}

export function commentKitBug({ shape, text, project = '' }) {
  try {
    const root = filingStoreRoot();
    const open = root && shape && !isGateDryRun() ? openKitBugFor(root, shape) : null;
    if (!open) return null;
    const where = project ? ` in ${project}` : '';
    appendFileSync(open.path, `- [${stamp()}] (comment) update${where}: ${String(text).replace(/\s+/g, ' ').slice(0, EXAMPLE_MAX)}\n`);
    return { id: (/^id:\s*(\S+)/m.exec(open.text) || [, ''])[1] };
  } catch {
    return null;
  }
}

// What openKitBugs needs from one ticket, computed once per file change (stat-keyed cache):
// the kit store holds hundreds of tickets and opening each one costs ~0.4 ms.
function bugRow(path) {
  const text = readFileSync(path, 'utf8');
  return {
    open: ANY_LABEL.test(text) && !CLOSED.test(text),
    queued: QUEUED.test(text),
    status: (/^status:\s*(\S+)/m.exec(text) || [, ''])[1],
    id: (/^id:\s*(\S+)/m.exec(text) || [, ''])[1],
    title: (/^title:\s*(.+)$/m.exec(text) || [, ''])[1],
    priority: (/^priority:\s*(\S+)/m.exec(text) || [, ''])[1],
    asked: Number((/^asked:\s*(\d+)/m.exec(text) || [, 1])[1]),
    created: Date.parse((/^created:\s*(\S+)/m.exec(text) || [, ''])[1]) || 0,
    touched: statSync(path).mtimeMs,
  };
}

// A `doing` ticket is claimed by some session's kit agent while the agent keeps touching it (status, notes, ticks).
// A claim untouched for CLAIM_TTL_MS belongs to a dead agent and the ticket counts as unclaimed again.
export const CLAIM_TTL_MS = 4 * 60 * 60 * 1000;
const claimed = (r, now) => r.status === 'doing' && now - r.touched < CLAIM_TTL_MS;

const rankOf = (priority) => {
  const rank = PRIORITY_ORDER.indexOf(priority);
  return rank < 0 ? PRIORITY_ORDER.length : rank;
};
// Highest priority first, then the most-asked, then the newest: the bug that matters most is never lost in file order.
const byUrgency = (a, b) => rankOf(a.priority) - rankOf(b.priority) || b.asked - a.asked || b.created - a.created;

/** The open kit tickets with no agent yet, most urgent first: { bugs: first `limit`, total }. */
export function openKitBugPage(limit = 8) {
  const root = kitStoreRoot();
  if (!root) return { bugs: [], total: 0 };
  const dir = join(root, '.ai', 'tickets');
  const files = statMarkdownFiles(dir, (n) => n.startsWith('_') || n === 'INDEX.md');
  const now = Date.now();
  const rows = statCached(`kit-bugs-${pathKey(dir)}`, files, bugRow)
    .filter((r) => r.open && !claimed(r, now))
    .sort(byUrgency);
  return { bugs: rows.slice(0, limit).map(({ id, title, status, priority, queued }) => ({ id, title, status, priority, queued })), total: rows.length };
}

export const openKitBugs = (limit = 8) => openKitBugPage(limit).bugs;

const SHOWN_TITLE_MAX = 120;
const clipTitle = (s) => (s.length > SHOWN_TITLE_MAX ? s.slice(0, SHOWN_TITLE_MAX - 1) + '…' : s);

/** The kit-ticket rule orient replays with the open kit tickets (KIT-D094, KIT-D145). */
export const STANDING_KIT_AGENT = 'Policy (KIT-D094, KIT-D145): ticket every kit misbehaviour at once and dispatch its fix the same turn, bill or no bill; ONE standing kit agent (writer in the claude-kit checkout, reused warm) takes them. No inline kit diagnosis by the orchestrator.';

/** Orient's OPEN block for open kit tickets: [] when none are open. */
export function kitBugBlock(page = openKitBugPage()) {
  const { bugs, total = bugs.length } = Array.isArray(page) ? { bugs: page } : page;
  if (!bugs.length) return [];
  return [
    `--- OPEN kit tickets, dispatch a fix agent for each now (KIT-D145): open kit-bug / kit-feature tickets, ${total} open, showing ${bugs.length} (never a workaround) ---`,
    `  ${STANDING_KIT_AGENT}`,
    ...bugs.map((b) => `  ${b.id}${b.priority ? ` [${b.priority}]` : ''} — ${clipTitle(b.title)}`),
    '',
  ];
}
