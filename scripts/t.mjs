#!/usr/bin/env node
// t.mjs — the ONE tool for STRUCTURED mutations of the .ai store (KIT-T075 / KIT-D032).
//
// Every store-integrity failure in the review was a hand-edit failure: stale `doing`, INDEX
// drift, template placeholder text shipped in supersede fields, self-asserted statuses. This
// CLI centralizes the invariants — markdown files stay the durable truth, but the STRUCTURED
// parts (status, criterion ticks, typed links, scaffolding a new ticket) flow through one
// tool that validates, stamps history, regenerates the indexes, and ingests the cache in the
// SAME invocation. PROSE sections (Description / Notes body) stay direct-edit (Edit) — the
// boundary is "enforce structure with a tool, never lock the prose".
//
//   t new <type> "<title>" [--priority <p>] [--not-dup <id,...>] [--root <dir>]   scaffold a ticket (id minted,
//                                                   never picked); refuses when an open ticket looks like the
//                                                   same work (t-dedup.mjs) unless --not-dup names the items checked
//   t status <id> <state> [--human] [--note "…"] [--fixed-commit <sha>] [--no-trail-check "<reason>"] [--remaining "…"]
//                                                   (todo on a ticket with landed commits needs --remaining)
//   t status <id> done --lapsed                    review → done once 14d idle with no maintainer feedback (KIT-D107);
//                                                   the only door past human_only / uat for that move
//   t tick <id> <ordinal|substring> [--note "…"]   check an acceptance box (ordinal = printed position, ticked or not)
//   t untick <id> <ordinal|substring>               uncheck one (same ordinal)
//   t criterion <id> "<text>"                       append an acceptance criterion
//   t link <id> <rel> <target>                      supersedes|superseded_by|regressed_from|
//                                                   causing_commit|fixed_commit|parent|link; a supersede link
//                                                   writes both files (newer.supersedes, older.superseded_by)
//   t unlink <id> <rel> <target>                    remove that link (both sides of a supersede; the retired
//                                                   ticket returns to its prior status)
//   t files <id> <path...> [--add | --remove]       the ticket's files: list becomes these paths (--add / --remove edit it)
//   t edit <id> --section Description|Plan|Notes|Body --file <path>   replace one section, or the whole body, of an item (History line stamped)
//   t move <id> <repo-path>                         promote an item into an adopted repo's .ai/
//   t receipt [--since <sha|30m|2h>]                print the landing receipt skeleton (writes nothing; scripts/t-receipt.mjs)
//
// IDs are NEVER hand-picked — `t new` mints via id-reserve.reserveNextId (KIT-D011). Every subcommand
// fails loudly on an unknown id rather than inventing one. After a mutation the CLI refreshes
// the derived board (index-tickets, which also reconciles supersede edges) and ingests the
// SQLite cache — both fail-open, so a missing engine never wedges a mutation.

import { writeFileSync, mkdirSync, existsSync, readFileSync } from 'node:fs';
import { join, dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { readIdConfig, idExists, fileForId } from './id-utils.mjs';
import { reserveNextId } from './id-reserve.mjs';
import { splitFrontmatter, field } from './frontmatter.mjs';
import { buildComment, parseComments, recordAck } from './comments.mjs';
import { resolveUser } from './identity.mjs';
import { appendUnderSection, stamp } from './md-body.mjs';
import { addCriterion, setCriterionAt, tickCriterion, untickCriterion } from './criteria.mjs';
import { wantsHelp } from './cli-help.mjs';
import { readProvenanceGate, trailGate } from './provenance.mjs';
import { resolveStoreRoot, refuseIfExcluded } from '../hooks/lib.mjs';
import { readConfig } from './t-config.mjs';
import { findDuplicates, refusal } from './t-dedup.mjs';
import { findTicket } from './t/ticket-file.mjs';
import { setStatus } from './t/status.mjs';
import { link, unlink, LINK_REL_NAMES } from './t/link.mjs';
import { setFiles } from './t/files.mjs';
import { askQuestion, resolveQuestionFile } from './t/ask.mjs';
import { isMain } from './is-main.mjs';
import { runVerb } from './t-verbs.mjs';
import { splitDraft } from './t-draft.mjs';
import { ID_VERBS, storeRootForId } from './t/id-store.mjs';

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));

export { readConfig, findTicket, setStatus, link, unlink };

// --- t new ---------------------------------------------------------------------------------

// Scaffold a ticket: mint the id (next-id owns minting), filename = id, complete VALID
// frontmatter + the section skeleton. The prose body stays a placeholder the author fills via
// Edit — this kills the T039-T043 class where a hand-copied template shipped with KIT-T000 and
// `<short imperative title>` still in the fields.
// The Notes section recording which near-matches `t new --not-dup` was told are different work.
function notDupNotes(ids, draftNotes = '') {
  const lines = [ids && ids.length ? `Checked as possible duplicates and judged different work (--not-dup): ${ids.join(', ')}` : '', draftNotes].filter(Boolean);
  return lines.length ? `\n## Notes\n${lines.join('\n')}\n` : '';
}

export function scaffoldNew(root, type, title, opts = {}) {
  const { classifications, ticketTypes, routes, priorities, classPriority } = readConfig(root);
  if (!type) throw new Error('t new: a <type> is required');
  if (classifications.length && !classifications.includes(type)) {
    throw new Error(`t new: unknown type '${type}' (config.classifications: ${classifications.join(', ')})`);
  }
  // A classification routed to another store is NOT a ticket type. `t new decision` used to mint a
  // TICKET id and write it to tickets/ with `type: decision` — the item then lived on the board
  // with a T id while the decisions store never heard of it, and the D counter kept its old max.
  if (ticketTypes.length && !ticketTypes.includes(type)) {
    throw new Error(`t new: '${type}' is not a ticket type — config.classifications routes it to ` +
      `'${routes[type]}', not the ticket board. Ticket types: ${ticketTypes.join(', ')}. ` +
      `To file this one: cap ${type} "…", and triage routes it to ${routes[type]}.`);
  }
  if (!title || !title.trim()) throw new Error('t new: a non-empty "<title>" is required');
  if (/[\n\r]/.test(title)) throw new Error('t new: a title is a single line — put the detail in the Description');
  // A caller with more than a title (the web form) seeds priority + Description here rather than
  // rewriting the file afterwards: the scaffold shape has exactly one owner.
  // Absent an explicit --priority, the type's own `classifications.<type>.priority` decides
  // (KIT-T141) — a bug scaffolded `medium` in a project whose config calls every bug `high`.
  const priority = opts.priority ? String(opts.priority).trim() : (classPriority[type] || 'medium');
  if (!priorities.includes(priority)) {
    throw new Error(`t new: unknown priority '${priority}' (config.priorities: ${priorities.join(', ')})`);
  }
  const draft = splitDraft(opts.description);
  const description = draft.description || '<!-- what and why — fill in via Edit -->';
  const criteria = draft.criteria || '- [ ]';
  const plan = draft.plan || '1.';
  const id = reserveNextId(root, 'tickets');
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 48) || 'ticket';
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  const path = join(root, '.ai', 'tickets', `${id}-${slug}.md`);
  if (existsSync(path)) throw new Error(`t new: ${path} already exists`);
  // The slug varies per title, so the path check above misses a same-id/different-slug
  // collision — the shape that put five duplicate-id tickets on gridiron's board (KIT-T166).
  const aiDir = join(root, '.ai');
  if (idExists(aiDir, id)) {
    throw new Error(`t new: refusing to create '${id}' — that id already exists (${fileForId(aiDir, id)})`);
  }
  const doc = `---
id: ${id}
title: ${title.trim()}
type: ${type}
status: todo
priority: ${priority}
milestone:
labels: []
links: []
files: []
supersedes:
superseded_by:
created: ${now}
updated: ${now}
---

## Description
${description}

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
${criteria}

## Plan
${plan}
${notDupNotes(opts.notDup, draft.notes)}
## History
- [${stamp()}] (created) ${type} — ${title.trim()}
`;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, doc);
  return { id, path };
}

// --- t tick / t untick / t criterion --------------------------------------------------------

// criteria.mjs owns WHICH line a selector means and the History stamp; this layer owns locating
// the ticket and writing the transformed body back — so the CLI and the web API mutate criteria
// through the same invariants (KIT-T153).
function mutateCriteria(root, id, transform) {
  const t = findTicket(root, id);
  if (!t.parts) throw new Error(`${id}: no frontmatter block`);
  const { body, criterion } = transform(t.parts.rest);
  writeFileSync(t.path, t.parts.open + t.parts.fm + t.parts.close + body);
  return { id, criterion, path: t.path };
}

// `selector` is a 1-based ordinal among ALL the criteria as printed (KIT-T551), or a substring that
// must match exactly one criterion eligible for the act (open for a tick, checked for an untick).
export const tick = (root, id, selector, opts = {}) =>
  mutateCriteria(root, id, (body) => tickCriterion(body, selector, { ...opts, id }));

export const untick = (root, id, selector, opts = {}) =>
  mutateCriteria(root, id, (body) => untickCriterion(body, selector, { ...opts, id }));

// Index-addressed toggle for clients that render the criterion list (the web UI) instead of
// counting open boxes.
export const setCriterion = (root, id, index, checked, opts = {}) =>
  mutateCriteria(root, id, (body) => setCriterionAt(body, index, checked, { ...opts, id }));

export const addCriterionTo = (root, id, text, opts = {}) =>
  mutateCriteria(root, id, (body) => addCriterion(body, text, { ...opts, id }));

// --- t comment ----------------------------------------------------------------------------

// Append a durable authored comment as a History `(comment)` event. Multi-line / long prose
// spills to ## Notes with the History line referencing it (comments.buildComment owns the
// shape). @mentions are DERIVED on read, never stored. Pure markdown mutation; the CLI main
// wraps this with the index/cache refresh (comment activity lands in the cache history table).
export function comment(root, id, text, opts = {}) {
  const author = (opts.author || '').trim();
  if (!author) throw new Error('t comment: --author <who> is required');
  if (text === undefined || !String(text).trim()) throw new Error('t comment: a non-empty "<text>" is required');
  const t = findTicket(root, id);
  if (!t.parts) throw new Error(`${id}: no frontmatter block`);
  const built = buildComment(t.parts.rest, { id, author, text, ts: stamp() });
  let body = appendUnderSection(t.parts.rest, 'History', built.historyLine);
  if (built.notesBlock) body = appendUnderSection(body, 'Notes', built.notesBlock);
  writeFileSync(t.path, t.parts.open + t.parts.fm + t.parts.close + body);
  return { id, ref: built.ref, ordinal: built.ordinal, mentions: built.mentions, spilled: !!built.notesBlock, path: t.path };
}

// --- t ack --------------------------------------------------------------------------------

// Record a per-agent read receipt for one comment. The reference is `<id>#<ordinal>` — the
// ticket id plus the comment's 1-based ordinal (append-only, so unambiguous). Verifies the
// comment exists before writing the receipt; acked mentions stop surfacing at orient/drain.
export function ack(root, refToken, opts = {}) {
  const agent = (opts.agent || '').trim();
  if (!agent) throw new Error('t ack: --agent <name> is required');
  const m = String(refToken || '').match(/^([A-Za-z]+-[A-Za-z]?\d+)#(\d+)$/);
  if (!m) throw new Error(`t ack: reference must be <id>#<comment-ordinal> (e.g. KIT-T130#2), got '${refToken}'`);
  const id = m[1];
  const ordinal = parseInt(m[2], 10);
  const t = findTicket(root, id);
  const comments = parseComments(t.parts ? t.parts.rest : t.text);
  const target = comments.find((c) => c.ordinal === ordinal);
  if (!target) throw new Error(`${id}: no comment #${ordinal} (ticket carries ${comments.length} comment(s))`);
  const rec = recordAck(root, { ref: `${id}#${ordinal}`, agent, ts: target.tsKey });
  return { id, ref: rec.ref, agent: rec.agent, already: rec.already, mentions: target.mentions };
}

// --- write-time structure lint (shared with hooks/ingest-data.mjs) -------------------------

const PLACEHOLDERS = [
  /id:\s*[A-Za-z]+-[A-Za-z]?0+\b/, // the template sentinel id (KIT-T000)
  /title:\s*<[^>]+>/, // <short imperative title>
  /<YYYY-MM-DD/, // unfilled timestamp placeholder
];

// Surface STRUCTURAL problems on a store file — named, never blocking. Returns a list of
// human-readable warnings (empty = clean). The hook fails open: it emits these to stderr and
// always exits 0, so a malformed file is flagged but the write still lands (suspenders to the
// CLI's belt). Prose is never judged here — only the frontmatter envelope + leftover template.
export function lintStoreText(text, relpath = '') {
  const warns = [];
  const needsFm = /(^|[\\/])(tickets|decisions)[\\/]/.test(relpath) || relpath === '';
  const parts = splitFrontmatter(text);
  if (!parts) {
    if (needsFm && /^---/.test(text)) warns.push('frontmatter: opening `---` without a closing `---` (malformed block)');
    return warns;
  }
  if (!field(parts.fm, 'id')) warns.push('frontmatter: missing `id:`');
  const status = field(parts.fm, 'status');
  if (parts.fm.match(/^status:/m) && !status) warns.push('frontmatter: empty `status:`');
  for (const re of PLACEHOLDERS) {
    if (re.test(parts.fm)) { warns.push('frontmatter: unfilled template placeholder still present (run `t new`, do not copy the template by hand)'); break; }
  }
  return warns;
}

// --- evidence floor (shared with commit-gate + ingest-data; KIT-T061) ----------------------

// The explicit, documented non-evidence path — same philosophy as the commit gate's [no-log:].
export const NO_TEST_ESCAPE = /\[no-test:\s*[^\]]+\]/i;

// What COUNTS as test evidence in a ticket's Notes/History (or a frontmatter fixed_commit):
// a test file path, a suite-run reference, or a commit sha. Deliberately broad — the floor is a
// floor, and over-strictness causes false blocks; the explicit [no-test:] escape is the relief
// valve, not a tight evidence grammar.
export const EVIDENCE_PATTERNS = [
  /\b[\w./-]+\.(?:test|spec)\.[a-z]+\b/i,        // scripts/foo.test.mjs, app.spec.ts
  /\btests?[\\/][\w./-]+/i,                        // a test/ or tests/ path
  /\b(?:npm|pnpm|yarn)\s+test\b/i,                // suite-run reference
  /\bnode\s+--test\b/i,
  /\b(?:pytest|go\s+test|cargo\s+test|jest|vitest|mocha)\b/i,
  /\b\d+\s+(?:pass(?:ed|ing)|tests? pass)/i,      // "43 passed", "5 passing"
  /\bsuite green\b/i,
  /\b[0-9a-f]{7,40}\b/,                            // a test/fixing commit sha
];

// Resolve whether a ticket file's text sits at its CLOSING transition for the project's uat
// resolution (KIT-D034) and whether it carries the required evidence. PURE — the commit-gate
// (blocker) and ingest-data (advisory) decide what to DO with `needsEvidence`. The closing
// transition is doing→review where uat resolves `required`, doing→done where `none`; a
// per-ticket `uat:` frontmatter field overrides the project default.
export function evidenceFloor(text, uatDefault = 'required') {
  const parts = splitFrontmatter(text);
  const status = parts ? field(parts.fm, 'status') : '';
  const uat = (parts && field(parts.fm, 'uat')) || uatDefault;
  const closing = uat === 'required' ? 'review' : 'done';
  const atClosing = status === closing;
  const hasEvidence = EVIDENCE_PATTERNS.some((re) => re.test(text));
  const hasEscape = NO_TEST_ESCAPE.test(text);
  return { status, closing, atClosing, hasEvidence, hasEscape, needsEvidence: atClosing && !hasEvidence && !hasEscape };
}

// --- refresh (CLI-only side effect) --------------------------------------------------------

// Regenerate the derived board + ingest the cache after a mutation, BOTH fail-open. index-tickets
// also runs the supersede reconcile/dedup pass, so a one-sided edge is made consistent here.
// The ticket-start trail check. Fail-open on a query error: a missing cache/engine must never
// stop a status transition — the trail is guidance, the markdown is the truth.
export async function startTrail(root, id, escape = '') {
  let trail = [];
  try {
    const { query } = await import('./q-lib.mjs');
    const { rows } = await query('trail', [id], { cwdRoot: root });
    trail = Array.isArray(rows) ? rows : [];
  } catch {
    return { level: 'ok', lines: ['  (trail unavailable — no cache and no scan)'], message: '' };
  }
  return trailGate({ id, trail, gate: readProvenanceGate(root), escape });
}

// The board regen never holds a mutation open: a wedged indexer is killed after this long (KIT-T536).
const REFRESH_TIMEOUT_MS = Number(process.env.CLAUDE_KIT_REFRESH_TIMEOUT_MS) || 60_000;

export async function refresh(root) {
  try {
    execFileSync('node', [process.env.CLAUDE_KIT_INDEXER || join(SCRIPT_DIR, 'index-tickets.mjs'), root], { stdio: 'ignore', windowsHide: true, timeout: REFRESH_TIMEOUT_MS });
  } catch (e) {
    // Best-effort (a hung or slow indexer is killed at the timeout): the markdown is already the truth.
    process.stderr.write(`t: the item is written; the board index failed: ${String(e && e.message ? e.message : e).split('\n')[0]}\n`);
  }
  try {
    const { hydrate, defaultDbPath } = await import('./hydrate-db.mjs');
    await hydrate({ root, dbPath: defaultDbPath() });
  } catch { /* the cache is derived + optional — never a hard dependency */ }
}

// --- CLI -----------------------------------------------------------------------------------

function parseArgs(argv) {
  const flags = {};
  const pos = [];
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--human') flags.human = true;
    else if (a === '--lapsed') flags.lapsed = true;
    else if (a === '--note') flags.note = argv[++i];
    else if (a === '--fixed-commit') flags.fixedCommit = argv[++i];
    else if (a === '--remaining') flags.remaining = argv[++i];
    else if (a === '--priority') flags.priority = argv[++i];
    else if (a === '--author') flags.author = argv[++i];
    else if (a === '--agent') flags.agent = argv[++i];
    else if (a === '--session') flags.session = argv[++i];
    else if (a === '--by') flags.by = argv[++i];
    else if (a === '--root') flags.root = argv[++i];
    else if (a === '--file') flags.file = argv[++i];
    else if (a === '--from') flags.from = String(argv[++i] || '').split(',').map((x) => x.trim()).filter(Boolean);
    else if (a === '--section') flags.section = argv[++i];
    else if (a === '--description') flags.description = argv[++i];
    else if (a === '--body') flags.body = argv[++i];
    else if (a === '--links') flags.links = String(argv[++i] || '').split(',').map((x) => x.trim()).filter(Boolean);
    else if (a === '--answerable-by') flags.answerableBy = argv[++i];
    else if (a === '--append') flags.append = true;
    else if (a === '--fix') { flags.fix = [argv[++i], argv[++i]]; if (flags.fix.some((x) => x === undefined)) { console.error('t: --fix takes <old> <new>'); process.exit(2); } }
    else if (a === '--all') flags.all = true;
    else if (a === '--drop') flags.drop = argv[++i];
    else if (a === '--status-to') flags.statusTo = argv[++i];
    else if (a === '--promoted') flags.promoted = argv[++i];
    else if (a === '--summary') flags.summary = argv[++i];
    else if (a === '--title') flags.title = argv[++i];
    else if (a === '--type') flags.type = argv[++i];
    else if (a === '--replace') flags.replace = true;
    else if (a === '--add') flags.add = true;
    else if (a === '--remove') flags.remove = true;
    else if (a === '--skip') flags.skip = true;
    else if (a === '--not-dup') flags.notDup = String(argv[++i] || '').split(',').map((s) => s.trim()).filter(Boolean);
    else if (a === '--since') flags.since = argv[++i];
    else if (a === '--regressed-from') flags.regressedFrom = argv[++i];
    else if (a === '--causing-commit') flags.causingCommit = argv[++i];
    else if (a === '--no-trail-check') flags.noTrailCheck = argv[++i] || '(no reason given)';
    else if (a === '--ticket') flags.ticket = argv[++i];
    else if (a === '--no-work') flags.noWork = argv[++i] || '';
    else if (a === '--supersedes') flags.supersedes = argv[++i];
    else if (a === '--signs') flags.signs = argv[++i];
    else if (a === '--amends') flags.amends = argv[++i];
    else if (a === '--drop-supersedes') flags.dropSupersedes = argv[++i];
    else if (a === '--decided-by') flags.decidedBy = String(argv[++i] || '').split(',').map((x) => x.trim()).filter(Boolean);
    else if (a === '--reason') flags.reason = argv[++i];
    else if (a === '--run') flags.run = argv[++i];
    else if (a === '--do') flags.do = argv[++i];
    else if (a === '--owner') flags.owner = argv[++i];
    else if (a.startsWith('--') && a !== '--help') { console.error(`t: unknown flag ${a}`); process.exit(2); }
    else pos.push(a);
  }
  return { flags, pos };
}

async function main() {
  refuseIfExcluded('t');
  const { flags, pos } = parseArgs(process.argv.slice(2));
  const [cmd, ...rest] = pos;
  // ONE resolution rule (KIT-T189): an explicit --root, else the nearest store above the cwd,
  // else the unbounded catch-all. The cwd stays the last resort so an uninitialized machine
  // still errors the way it always did.
  const resolved = flags.root || resolveStoreRoot(process.cwd()) || process.cwd();
  // A framework item id (RG-T390) run from a game that consumes the framework addresses the framework store (KIT-T1443).
  const root = !flags.root && ID_VERBS.has(cmd) ? storeRootForId(resolved, rest[0]) : resolved;
  const usage = 'usage: t <new|note|notes|edit|epic|request|question|session|config|decide|revise|sign|triage|status|tick|untick|criterion|link|files|comment|ack|asked|ask|resolve|move|receipt|red-by-design|uat> …  (t uat --run "<what he runs>" --do "<what to do in it>": record a UAT handoff | t files <id> <path...> [--add | --remove]: set, add to or remove from the ticket files: list | t red-by-design add <test> --decided-by <id,...> --reason "<why>" [--owner <who>] | remove <test> | list: the named-debt tests the red-test gate exempts | t receipt [--since <sha|30m|2h>]: the landing receipt skeleton for the commits landed in this repo and its submodules | t new <type> "<title>" [--description "<text>" | --file <path>] [--regressed-from <id> --causing-commit <sha>: both required for a regression] | t note|epic|request|question "<title>" [--body|--file] | t notes <id> "<prose>" | t edit <id> --section Description|Plan|Notes|Body --file <path> | t session "<text>" [--append] | --replace --file <path> | t config get <dotted.key> | t config set <dotted.key> <value>… | t decide --file <draft.md> [--from <inbox-id,...>] [--ticket <id> | --no-work "<why>"] [--supersedes <id,...>] [--amends <KEY-D####N,...>] [--not-dup <id,...>] | t revise <decision-id> [--status-to <state>] [--summary "<text>"] [--promoted "<id|none (why)>"] [--ticket <id> | --no-work "<why>"] [--supersedes <id,...>] [--amends <KEY-D####N,...>] [--drop-supersedes <id,...|all>] [--file <draft.md>] | t sign <decision-id> <ticket-id...>: mark the tickets a decision signed (t decide --signs <ids> does it when recording) | t triage <inbox-file> [--type <t>] [--title "<text>"] [--skip] | t status <id> <state> [--human | --lapsed] | t tick <id> <ordinal|match> | t untick <id> <ordinal|match> | t criterion <id> "<text>" | t link <id> <rel> <target> | t comment <id> "<text>" --author <who> | t ack <id>#<n> --agent <name> | t asked <id> [--note <capture>] | t ask <Q-id> [--session <name>] | t resolve <Q-id> "<answer>" | t move <id> <repo-path>)';

  if (wantsHelp(process.argv.slice(2))) { process.stdout.write(usage + '\n'); return; }
  if (!cmd) { console.error(usage); process.exit(2); }

  if (await runVerb(cmd, rest, flags, root, refresh)) return;
  if (cmd === 'new') {
    const [type, ...titleWords] = rest;
    const title = titleWords.join(' ');
    if (flags.file) flags.description = readFileSync(flags.file, 'utf8');
    const { regressionLinks, applyRegressionLinks } = await import('./t/regression-links.mjs');
    let regression;
    try { regression = regressionLinks(type, flags); } catch (e) { console.error(e.message); process.exit(1); }
    if (!flags.notDup?.length && title.trim()) {
      const hits = await findDuplicates(root, title);
      if (hits.length) { console.error(refusal(title, hits)); process.exit(1); }
    }
    const { id, path } = scaffoldNew(root, type, title, flags);
    if (regression) applyRegressionLinks(root, id, regression);
    // The id prints before the index rebuild, which can take long on a loaded machine (KIT-T2171).
    process.stdout.write(`new: ${id} -> ${path.replace(resolve(root) + '/', '').replace(resolve(root) + '\\', '')}\n`);
    await refresh(root);
    return;
  }
  if (cmd === 'status') {
    const [id, state] = rest;
    if (!id || !state) { console.error('usage: t status <id> <state> [--human] [--note "…"] [--fixed-commit <sha>]'); process.exit(2); }
    // Trail-on-action (KIT-D028 / KIT-T048): starting work surfaces where the item CAME FROM,
    // and an item pointing at nothing upstream is called out. Warn by default, block only
    // where the project opts in (config `provenance.gate: block`).
    if (state === 'doing') {
      const verdict = await startTrail(root, id, flags.noTrailCheck);
      process.stdout.write(`trail: ${id}\n` + verdict.lines.join('\n') + '\n');
      if (verdict.level === 'block') { process.stderr.write('t: ' + verdict.message + '\n'); process.exit(1); }
      if (verdict.message) process.stderr.write('  ⚠ ' + verdict.message + '\n');
    }
    const r = setStatus(root, id, state, flags);
    await refresh(root);
    process.stdout.write(`status: ${r.id} ${r.from} → ${r.to}${r.archived ? ' (archived)' : ''}\n`);
    for (const w of r.warnings) process.stderr.write(`  ⚠ ${w}\n`);
    return;
  }
  if (cmd === 'tick' || cmd === 'untick') {
    const [id, selector] = rest;
    if (!id || selector === undefined) { console.error(`usage: t ${cmd} <id> <ordinal|substring> [--note "…"]`); process.exit(2); }
    const r = (cmd === 'tick' ? tick : untick)(root, id, selector, flags);
    await refresh(root);
    process.stdout.write(`${cmd}: ${r.id} ${cmd === 'tick' ? '✓' : '↺'} ${r.criterion}\n`);
    return;
  }
  if (cmd === 'criterion') {
    const [id, ...textWords] = rest;
    const text = textWords.join(' ');
    if (!id || !text.trim()) { console.error('usage: t criterion <id> "<text>"'); process.exit(2); }
    const r = addCriterionTo(root, id, text, flags);
    await refresh(root);
    process.stdout.write(`criterion: ${r.id} + ${r.criterion}\n`);
    return;
  }
  if (cmd === 'link' || cmd === 'unlink') {
    const [id, rel, target] = rest;
    if (!id || !rel || !target) { console.error(`usage: t ${cmd} <id> <rel> <target>   (rel: ${LINK_REL_NAMES.join(' | ')})`); process.exit(2); }
    const r = (cmd === 'link' ? link : unlink)(root, id, rel, target);
    await refresh(root);
    const sides = r.bothSides ? ` (${r.newer}.supersedes, ${r.older}.superseded_by)` : '';
    process.stdout.write(`${cmd}: ${r.id} ${r.rel} ${r.target}${sides}\n`);
    return;
  }
  if (cmd === 'files') {
    const [id, ...paths] = rest;
    if (!id || !paths.length) { console.error('usage: t files <id> <path...> [--add | --remove]   (without a flag the list becomes exactly these paths)'); process.exit(2); }
    if (flags.add && flags.remove) { console.error('t files: --add and --remove are exclusive'); process.exit(2); }
    const r = setFiles(root, id, paths, flags.add ? 'add' : flags.remove ? 'remove' : 'set');
    await refresh(root);
    process.stdout.write(`files: ${r.id} ${r.mode} -> ${r.files.join(', ')}\n`);
    return;
  }
  if (cmd === 'comment') {
    const [id, ...textWords] = rest;
    const stray = Object.keys(flags).filter((k) => !['author', 'file', 'root'].includes(k));
    if (stray.length) { console.error(`t comment: unsupported flag --${stray[0]} (takes --author, --file, --root)`); process.exit(2); }
    const text = flags.file ? readFileSync(flags.file, 'utf8').trim() : textWords.join(' ');
    if (!id || !text.trim()) { console.error('usage: t comment <id> "<text>" | --file <path> [--author <who>]'); process.exit(2); }
    // No --author: inside a Claude Code session (CLAUDECODE) the author is claude; a human at a shell
    // gets their resolved alias (KIT-T145), the identity /api/me reports.
    const author = flags.author || (process.env.CLAUDECODE ? 'claude' : resolveUser());
    const r = comment(root, id, text, { ...flags, author });
    await refresh(root);
    const mentioned = r.mentions.length ? ` — mentions ${r.mentions.map((m) => '@' + m).join(' ')}` : '';
    process.stdout.write(`comment: ${r.ref} by @${author}${r.spilled ? ' (body → Notes)' : ''}${mentioned}\n`);
    return;
  }
  if (cmd === 'asked') {
    const [id] = rest;
    if (!id) { console.error('usage: t asked <id> [--note <capture file or text>]'); process.exit(2); }
    const found = findTicket(root, id);
    if (!found) { console.error(`t asked: no ticket ${id}`); process.exit(2); }
    const { bumpAsked } = await import('./asked-again.mjs');
    const r = bumpAsked(found.path, flags.note || 'asked again', readConfig(root).priorities);
    await refresh(root);
    process.stdout.write(`asked: ${r.id} asked ${r.asked}x, priority ${r.from} -> ${r.to}
`);
    return;
  }
  if (cmd === 'ask' || cmd === 'resolve') {
    const [id, ...answerWords] = rest;
    const answer = answerWords.join(' ');
    if (!id || (cmd === 'resolve' && !answer.trim())) { console.error('usage: t ask <Q-id> [--session <name>] | t resolve <Q-id> "<answer>" [--by <who>]'); process.exit(2); }
    const r = cmd === 'ask' ? askQuestion(root, id, flags) : resolveQuestionFile(root, id, answer, flags);
    await refresh(root);
    process.stdout.write(cmd === 'ask' ? `ask: ${r.id} asked by ${r.session}\n` : `resolve: ${r.id} resolved by ${r.who}\n`);
    return;
  }
  if (cmd === 'decide') {
    if (!flags.file) { console.error('usage: t decide --file <draft.md> [--from <inbox-id,...>] [--ticket <id> | --no-work "<why>"] [--supersedes <id,...>] [--signs <ticket,...>] [--not-dup <id,...>]'); process.exit(2); }
    const { recordDecision, parseDraft } = await import('./t-decide.mjs');
    const { ruleRecordStep } = await import('../hooks/lib/rule-block.mjs');
    const { dedupVerdict } = await import('./t-decide-dedup.mjs');
    const text = readFileSync(flags.file, 'utf8');
    const { lines, refusal: duplicate } = await dedupVerdict(root, parseDraft(text), { notDup: flags.notDup, supersedes: flags.supersedes });
    if (lines.length) process.stdout.write(lines.join('\n') + '\n');
    if (duplicate) { console.error(duplicate); process.exit(1); }
    const r = recordDecision(root, text, { from: flags.from, ticket: flags.ticket, noWork: flags.noWork, supersedes: flags.supersedes, amends: flags.amends, signs: flags.signs, notDup: flags.notDup });
    await refresh(root);
    process.stdout.write(`decide: ${r.id} -> ${relative(root, r.path)}\n${r.said ? `${r.said}\n` : ''}`);
    if (r.unsigned) process.stdout.write(`this decision says it signs work and names ${r.unsigned.join(', ')}: mark them signed with  t sign ${r.id} ${r.unsigned.join(' ')}  (KIT-T1820)\n`);
    const ruleStep = ruleRecordStep(text);
    if (ruleStep) process.stdout.write(`${ruleStep}\n`);
    if (r.mirrored) process.stdout.write(`mirrored: ${r.id} -> ${r.mirrored.ticket} in the framework store (KIT-T943)\n`);
    if (r.mirrorError) process.stderr.write(`mirror failed (${r.mirrorError}): file the framework ticket by hand and add promoted: <id> to ${r.id}\n`);
    if (r.sessionError) process.stderr.write(`ACTION REQUIRED: the anchor note failed (${r.sessionError}). The anchor is stale until you run: t session "decided ${r.id}: <title>"\n`);
    return;
  }
  if (cmd === 'revise') {
    const [id] = rest;
    if (!id) { console.error('usage: t revise <decision-id> [--status-to <state>] [--summary "<text>"] [--promoted "<KIT-D###|RG-D###|none (why)>"] [--supersedes <id,...>] [--amends <KEY-D####N,...>] [--drop-supersedes <id,...|all>] [--file <draft.md>]'); process.exit(2); }
    const { reviseDecision } = await import('./t-revise.mjs');
    const r = reviseDecision(root, id, { status: flags.statusTo, summary: flags.summary, promoted: flags.promoted, ticket: flags.ticket, noWork: flags.noWork, supersedes: flags.supersedes, amends: flags.amends, dropSupersedes: flags.dropSupersedes, draftText: flags.file ? readFileSync(flags.file, 'utf8') : '' });
    await refresh(root);
    process.stdout.write(`revise: ${r.id} changed ${r.changed.join(', ')} -> ${relative(root, r.path)}\n`);
    return;
  }
  if (cmd === 'triage') {
    const { triageCapture } = await import('./t-triage.mjs');
    const r = triageCapture(root, rest[0], flags, scaffoldNew);
    await refresh(root);
    process.stdout.write(r.id ? `triage: ${r.id} -> ${relative(root, r.path)} (capture moved to ${r.moved})\n` : `triage: skipped, capture moved to ${r.moved}\n`);
    return;
  }
  if (cmd === 'move') {
    const [id, destPath] = rest;
    if (!id || !destPath) { console.error('usage: t move <id> <repo-path>'); process.exit(2); }
    const { moveItem } = await import('./t-move.mjs');
    const r = await moveItem(root, id, destPath);
    await refresh(root);
    await refresh(r.destRoot);
    process.stdout.write(`move: ${r.from} → ${r.to} in ${r.destRoot} (pointer left at ${r.pointer})\n`);
    return;
  }
  if (cmd === 'receipt') {
    const { runReceipt } = await import('./t-receipt.mjs');
    runReceipt(flags);
    return;
  }
  if (cmd === 'ack') {
    const [refToken] = rest;
    if (!refToken) { console.error('usage: t ack <id>#<comment-ordinal> --agent <name>'); process.exit(2); }
    const r = ack(root, refToken, flags);
    process.stdout.write(`ack: ${r.ref} by ${r.agent}${r.already ? ' (already acked)' : ''}\n`);
    return;
  }
  console.error(`t: unknown subcommand '${cmd}'\n${usage}`);
  process.exit(2);
}

if (isMain(import.meta.url)) {
  main().catch((e) => {
    process.stderr.write('t: ' + (e && e.message ? e.message : e) + '\n');
    process.exit(1);
  });
}
