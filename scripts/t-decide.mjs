// `t decide --file <draft.md>` — record a decision through the CLI (KIT-T481). A decision is a
// file in `.ai/decisions/`; this is the sanctioned writer, so recording one never depends on a
// hand Write of that folder. The draft is validated before an id is minted, so a bad draft burns
// no id.
//
// A draft: frontmatter with `title:` (one line) and optional `summary:`, `date:` (YYYY-MM-DD,
// default today), `supersedes:`, `source:`, `id:`; a body holding `**Decision:**` and `**Why:**`. The body lands as written
// except that every bold label starts its own paragraph (md-labels.mjs, KIT-D188).
// A `source:` naming the maintainer also needs a `**Maintainer:**` paragraph quoting their words verbatim;
// what the assistant added goes in `**Assistant-added:**` (decision-attribution.mjs). Where the maintainer is quoted, a title his
// words do not hold is refused; a short title part and a sentence of the summary or Decision like it are marked (decision-support.mjs).
// A quoted answer that rejects its question is refused until `[re-asked: "<his words>"]` or `[not-ruled: <what>]` (decision-rejected-answer.mjs).
// The id is the store's next one (id-reserve). A draft `id:` is claimed exactly or refused (taken
// on disk, at or below the store's highest, or reserved by another creator), so a cite written
// against the draft id never points at a different decision.
//
// `--ticket <id>` (or `implemented_by:` in the draft) names the ticket that builds the decision; `--no-work "<why>"` (or `no_work:`)
// says it needs none. Both lines are written, empty when unset: orient lists such a decision as RULED, NOT BUILT once it is a day
// old (hooks/lib/orient/ruled-not-built.mjs). `--supersedes <id,...>` adds to the draft's `supersedes:`; `--amends <KEY-D####N,...>` records a clause-level replacement (`amends:`, decision-amends.mjs); `--not-dup <id,...>`
// records the decisions read before a near-duplicate was recorded (t-decide-dedup.mjs runs the check before this writer).
//
// `--signs <ticket,...>` (or `signs:`) marks the named tickets signed by this decision (t-sign.mjs, KIT-T1820): each gains `signed_by:` and a
// History line, and orient lists signed tickets that are not built. A decision that says it signs work and names tickets without it
// returns them as `unsigned`, for the `t sign` step.
//
// `--from <inbox-id,...>` names the inbox notes the decision promotes (KIT-T938): each moves to inbox/triaged/
// once the decision is written, and an unknown id refuses before an id is minted.
//
// A decision that settles a framework concern in a game store is also mirrored into the framework store as an open ticket
// (KIT-T943); the decision gains `promoted: <ticket>`.
//
// A Decision paragraph that restates an open decision (the question gate's clause matcher) is refused unless the draft cites
// that id or carries `[restates-ok: <why>]` (t-decide-restate.mjs, KIT-T1315).
//
// The decision also adds a dated `decided <id>: <title>` line to `.ai/SESSION.md` through `t session`'s writer (KIT-T1139).
//
// `recordDecision(root, draftText, { from, ticket, noWork, supersedes, notDup })` → { id, path, cleared, mirrored?: { ticket, aiDir }, mirrorError?, sessionError? }.

import { existsSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { field, frontmatterBlock, splitFrontmatter } from './frontmatter.mjs';
import { attributionProblem } from './decision-attribution.mjs';
import { rejectedAnswerProblem } from './decision-rejected-answer.mjs';
import { marked, markedDecision, markedTitle, tellMarked, titleProblem } from './decision-support.mjs';
import { reserveId, reserveNextId } from './id-reserve.mjs';
import { maxStoreNum, readIdConfig } from './id-utils.mjs';
import { resolveInboxNotes } from '../hooks/lib/inbox-rulings.mjs';
import { moveCapToTriaged } from './triage/write-item.mjs';
import { mirrorDecision } from './framework-mirror.mjs';
import { writeSession } from './t-session.mjs';
import { findItemFile } from './q-show.mjs';
import { restateRefusal, restatedDecisions } from './t-decide-restate.mjs';
import { amendRefs, checkedAmends, mergedAmends } from './decision-amends.mjs';
import { checkedSigns, stampSigned, unsignedNamed } from './t-sign.mjs';
import { labelParagraphs } from './md-labels.mjs';

const SLUG_MAX = 64;
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const KEYS = ['title', 'summary', 'date', 'supersedes', 'amends', 'source', 'implemented_by', 'no_work', 'signs'];

export function parseDraft(text) {
  const fm = frontmatterBlock(text);
  const split = splitFrontmatter(text);
  if (!fm || !split) throw new Error('t decide: the draft needs a --- frontmatter block');
  const get = (k) => (field(fm, k) || '').trim();
  const draft = Object.fromEntries(KEYS.map((k) => [k, get(k)]));
  draft.id = get('id');
  draft.body = split.rest.replace(/^\r?\n/, '').trimEnd();
  if (!draft.title) throw new Error('t decide: title: is required');
  if (/[\r\n]/.test(draft.title)) throw new Error('t decide: title: is one line');
  if (!/\*\*Decision:\*\*/.test(draft.body)) throw new Error('t decide: the body needs a **Decision:** paragraph');
  if (!/\*\*Why:\*\*/.test(draft.body)) throw new Error('t decide: the body needs a **Why:** paragraph');
  if (draft.date && !DATE.test(draft.date)) throw new Error(`t decide: date '${draft.date}' is not YYYY-MM-DD`);
  const misattributed = attributionProblem(draft.source, draft.body);
  if (misattributed) throw new Error(`t decide: ${misattributed}`);
  const rejected = rejectedAnswerProblem(draft.body);
  if (rejected) throw new Error(`t decide: ${rejected}`);
  const overstated = titleProblem(draft.title, draft.body);
  if (overstated) throw new Error(`t decide: ${overstated}`);
  return draft;
}

function claimExactly(root, dir, wanted) {
  const { key, pad } = readIdConfig(root);
  const num = Number((wanted.match(/-D(\d+)$/) || [])[1]);
  if (!key || !wanted.startsWith(`${key}-D`) || !Number.isInteger(num)) throw new Error(`t decide: id '${wanted}' is not a ${key}-D### id`);
  if (readdirSync(dir).some((f) => f.startsWith(`${wanted}-`) || f === `${wanted}.md`)) throw new Error(`t decide: ${wanted} already exists in ${dir}`);
  if (num <= maxStoreNum(root, 'decisions')) throw new Error(`t decide: ${wanted} is at or below the store's highest decision id; drop id: to take the next one`);
  const got = reserveId({ root, store: 'decisions', key, pad, floor: num - 1 }).id;
  if (got !== wanted) throw new Error(`t decide: ${wanted} is reserved by another creator (the next free is ${got}); drop id: or pick another`);
  return wanted;
}

// A framework-scope decision becomes an open ticket in the framework store this turn (framework-mirror.mjs); a failed
// mirror never loses the decision, it is reported.
function mirrored(root, path) {
  try {
    const hit = mirrorDecision(root, path);
    return hit ? { mirrored: { ticket: hit.ticket, aiDir: hit.aiDir } } : {};
  } catch (e) {
    return { mirrorError: e.message };
  }
}

// The decision's id and title go onto the SESSION.md anchor the way `t session` writes a note, so the anchor is never stale
// after a decision (KIT-T1139); a failed anchor write never loses the decision, it is reported.
function anchored(root, id, title) {
  try {
    writeSession(root, `decided ${id}: ${title}`);
    return {};
  } catch (e) {
    return { sessionError: e.message };
  }
}

const idList = (ids) => String(ids || '').split(/[\s,]+/).filter(Boolean);

// What the decision builds (`implemented_by:` a ticket) or why it needs no work (`no_work:`); an unknown ticket or a
// superseded id that names no item refuses before an id is minted.
function resolveLinks(root, draft, { ticket, noWork, supersedes, amends }) {
  const implementedBy = ticket || draft.implemented_by;
  const nothingToBuild = noWork || draft.no_work;
  if (implementedBy && nothingToBuild) throw new Error('t decide: --ticket and --no-work are exclusive: a decision is built by a ticket or needs no work');
  if (implementedBy && !findItemFile(implementedBy, root)) throw new Error(`t decide: ticket ${implementedBy} is not in the store; create it first (t new) or use --no-work "<why>"`);
  const added = idList(supersedes);
  const missing = added.find((id) => !findItemFile(id, root));
  if (missing) throw new Error(`t decide: supersedes ${missing}, which is not in the store`);
  const replaced = [...new Set([...idList(draft.supersedes), ...added])].join(' ');
  const allAmends = mergedAmends(draft.amends, amends);
  try { checkedAmends(allAmends, (id) => Boolean(findItemFile(id, root))); } catch (e) { throw new Error(`t decide: ${e.message}`); }
  return { implementedBy: implementedBy || '', noWork: nothingToBuild || '', supersedes: added.length ? replaced : draft.supersedes, amends: allAmends };
}

export function recordDecision(root, text, { from = [], ticket = '', noWork = '', supersedes = '', amends = '', signs = '', notDup = [] } = {}) {
  const draft = parseDraft(text);
  const links = resolveLinks(root, draft, { ticket, noWork, supersedes, amends });
  let signed;
  try { signed = checkedSigns(root, `${draft.signs} ${signs}`); } catch (e) { throw new Error(`t decide: ${e.message}`); }
  const restated = restatedDecisions(root, text, [...idList(links.supersedes), ...amendRefs(links.amends).map((r) => r.id), ...notDup]);
  if (restated.length) throw new Error(restateRefusal(restated));
  const notes = resolveInboxNotes(root, from);
  const dir = join(root, '.ai', 'decisions');
  const id = draft.id ? claimExactly(root, dir, draft.id) : reserveNextId(root, 'decisions');
  const slug = draft.title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, SLUG_MAX).replace(/-$/, '') || 'decision';
  const path = join(dir, `${id}-${slug}.md`);
  if (existsSync(path)) throw new Error(`t decide: ${path} already exists`);
  const date = draft.date || new Date().toISOString().slice(0, 10);
  const summary = marked(draft.summary, draft.body);
  const decision = markedDecision(labelParagraphs(draft.body));
  const title = markedTitle(draft.title, draft.body);
  tellMarked('t decide', [...title.clauses, ...summary.clauses, ...decision.clauses]);
  const head = [`id: ${id}`, `title: ${title.text}`, `summary: ${summary.text}`, `date: ${date}`, `supersedes: ${links.supersedes}`, `source: ${draft.source}`, `implemented_by: ${links.implementedBy}`, `no_work: ${links.noWork}`, ...(links.amends ? [`amends: ${links.amends}`] : []), ...(signed.length ? [`signs: ${[...new Set(signed)].join(' ')}`] : [])];
  const checked = notDup.length ? `\n\n**Checked, not duplicates:** ${notDup.join(', ')}` : '';
  writeFileSync(path, `---\n${head.join('\n')}\n---\n\n${decision.body}${checked}\n`);
  stampSigned(root, id, signed);
  const cleared = notes.map((file) => moveCapToTriaged(join(root, '.ai'), join('inbox', file)));
  const unsigned = signed.length ? [] : unsignedNamed(root, `${draft.title} ${draft.summary} ${draft.body}`);
  return { id, path, cleared, ...(unsigned.length ? { unsigned } : {}), ...mirrored(root, path), ...anchored(root, id, title.text) };
}
