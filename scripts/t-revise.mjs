// `t revise <decision-id> [--status-to <s>] [--summary "<text>"] [--promoted "<KIT-D###|RG-D###|none (why)>"] [--file <draft.md>]`: change a decision
// through the CLI. A draft (the `t decide` shape, every part optional) replaces the frontmatter keys it
// carries and, when non-empty, the body (which keeps **Decision:** and **Why:**). Flags win over the draft;
// `id:` never changes and `revised:` is stamped with the date.
//
//   reviseDecision(root, id, { status, summary, promoted, ticket, noWork, draftText, now }) -> { id, path, changed: string[] }
// `promoted` records where a project decision about kit or framework concerns was promoted to (KIT-D111).
// `ticket` sets `implemented_by:` (the ticket that builds the decision) and `noWork` sets `no_work:` (why none is needed): either
// takes the decision off orient's RULED, NOT BUILT list (KIT-T1225).
// `supersedes` (`--supersedes <id,...>`) adds decisions this one replaces to its `supersedes:` after the fact (KIT-T1374): a
// correction recorded only in prose leaves the old rule standing for every reader; `q show` and orient print the link.
// `amends` (`--amends <KEY-D####N,...>`) records that this decision replaces one clause of an older one, which stays in force;
// `dropSupersedes` (`--drop-supersedes <id,...|all>`) removes ids from `supersedes:` (narrow or clear it).

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { field, frontmatterBlock, splitFrontmatter } from './frontmatter.mjs';
import { findItemFile } from './q-show.mjs';
import { rejectedAnswerProblem } from './decision-rejected-answer.mjs';
import { marked, markedDecision, markedTitle, tellMarked, titleProblem } from './decision-support.mjs';
import { checkedAmends, mergedAmends, withoutSupersedes } from './decision-amends.mjs';
import { noteDecision } from './t-session.mjs';

const DRAFT_KEYS = ['title', 'summary', 'date', 'supersedes', 'amends', 'source', 'status', 'promoted', 'implemented_by', 'no_work'];
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const ID_KEY_RE = /^([A-Za-z][A-Za-z0-9]*-D\d+)$/;

function decisionFile(root, id) {
  if (!ID_KEY_RE.test(id)) throw new Error(`t revise: '${id}' is not a decision id (KEY-D###)`);
  const dir = join(root, '.ai', 'decisions');
  const name = readdirSync(dir).find((n) => n.endsWith('.md') && (n === `${id}.md` || n.startsWith(`${id}-`)));
  if (!name) throw new Error(`t revise: no decision ${id} in ${dir}`);
  return join(dir, name);
}

function draftChanges(draftText) {
  if (!draftText) return { fields: {}, body: '' };
  const fm = frontmatterBlock(draftText);
  const split = splitFrontmatter(draftText);
  const fields = {};
  if (fm) for (const k of DRAFT_KEYS) if (field(fm, k) !== null && field(fm, k) !== undefined && field(fm, k).trim() !== '') fields[k] = field(fm, k).trim();
  const body = (split ? split.rest : draftText).replace(/^\r?\n/, '').trimEnd();
  return { fields, body };
}

function setLine(frontLines, key, value) {
  const at = frontLines.findIndex((l) => l.startsWith(`${key}:`));
  const line = `${key}: ${value}`;
  if (at >= 0) frontLines[at] = line;
  else frontLines.push(line);
}

// The decision's `supersedes:` with each id of `list` added once; every id must be another decision of this store.
function addedSupersedes(root, id, current, list) {
  const ids = String(list).split(/[,\s]+/).filter(Boolean);
  for (const other of ids) {
    if (other === id) throw new Error(`t revise: ${id} cannot supersede itself`);
    decisionFile(root, other);
  }
  return [...new Set([...String(current || '').split(/\s+/).filter(Boolean), ...ids])].join(' ');
}

// `--amends` and `--drop-supersedes` change the clause-level and whole-decision links (decision-amends.mjs, KIT-T1755).
function linkChanges(root, id, fields, current, { supersedes, amends, dropSupersedes }) {
  if (/#/.test(supersedes || '')) throw new Error('t revise: --supersedes links a whole decision; a clause is --amends <KEY-D####N>');
  if (supersedes) fields.supersedes = addedSupersedes(root, id, fields.supersedes ?? current.supersedes, supersedes);
  if (dropSupersedes) {
    const before = fields.supersedes ?? current.supersedes ?? '';
    fields.supersedes = withoutSupersedes(before, dropSupersedes);
    if (fields.supersedes === before.trim()) throw new Error(`t revise: ${id} supersedes nothing named '${dropSupersedes}'`);
  }
  if (amends) {
    checkedAmends(amends, (other) => { try { return Boolean(decisionFile(root, other)); } catch { return false; } }, id);
    fields.amends = mergedAmends(fields.amends ?? current.amends, amends);
  }
}

// The new wording against the quotes the decision will hold (decision-support.mjs): an unheld title refuses, an unheld sentence of
// the summary or the new body is marked. A change of neither (a status, a link) is not judged. Returns the body to write.
function supportedWording(split, fields, body) {
  const quoting = body || split.rest;
  const heading = fields.title || body ? (fields.title || field(split.fm, 'title') || '') : '';
  const overstated = titleProblem(heading, quoting);
  if (overstated) throw new Error(`t revise: ${overstated}`);
  const title = markedTitle(heading, quoting);
  if (title.text !== heading) fields.title = title.text;
  const summary = marked(fields.summary, quoting);
  if (summary.clauses.length) fields.summary = summary.text;
  const decision = markedDecision(body);
  tellMarked('t revise', [...title.clauses, ...summary.clauses, ...decision.clauses]);
  return decision.body;
}

export function reviseDecision(root, id, { status, summary, promoted, ticket, noWork, supersedes, amends, dropSupersedes, draftText, now = new Date() } = {}) {
  const path = decisionFile(root, id);
  const text = readFileSync(path, 'utf8');
  const split = splitFrontmatter(text);
  if (!split) throw new Error(`t revise: ${id} has no frontmatter block`);
  const { fields, body } = draftChanges(draftText);
  linkChanges(root, id, fields, { supersedes: field(split.fm, 'supersedes'), amends: field(split.fm, 'amends') }, { supersedes, amends, dropSupersedes });
  if (status) fields.status = status;
  if (summary !== undefined && summary !== null) fields.summary = summary;
  if (promoted) fields.promoted = promoted;
  if (ticket && noWork) throw new Error('t revise: --ticket and --no-work are exclusive');
  if (ticket) {
    if (!findItemFile(ticket, root)) throw new Error(`t revise: ticket ${ticket} is not in the store`);
    fields.implemented_by = ticket;
  }
  if (noWork) fields.no_work = noWork;
  if (!Object.keys(fields).length && !body) throw new Error('t revise: nothing to change (give --status, --summary, --promoted, --ticket, --no-work, --supersedes, --amends, --drop-supersedes or --file)');
  if (fields.title && /[\r\n]/.test(fields.title)) throw new Error('t revise: title is one line');
  if (fields.date && !DATE.test(fields.date)) throw new Error(`t revise: date '${fields.date}' is not YYYY-MM-DD`);
  if (body && !(/\*\*Decision:\*\*/.test(body) && /\*\*Why:\*\*/.test(body))) throw new Error('t revise: a replacement body needs **Decision:** and **Why:** paragraphs');
  const rejected = rejectedAnswerProblem(body);
  if (rejected) throw new Error(`t revise: ${rejected}`);
  const written = supportedWording(split, fields, body);

  const block = frontmatterBlock(text);
  const frontLines = block.split(/\r?\n/);
  for (const [k, v] of Object.entries(fields)) setLine(frontLines, k, v);
  setLine(frontLines, 'revised', now.toISOString().slice(0, 10));
  const next = `---\n${frontLines.join('\n')}\n---${body ? `\n\n${written}\n` : split.rest}`;
  writeFileSync(path, next);
  if (content(next) !== content(text)) anchored(root, id, field(frontLines.join('\n'), 'title') || '', now);
  return { id, path, changed: [...Object.keys(fields), ...(body ? ['body'] : [])] };
}

// What a decision file says, apart from its revision stamp and line endings.
const content = (text) => text.replace(/\r\n/g, '\n').replace(/^revised:.*\n/m, '').trimEnd();

function anchored(root, id, title, now) {
  const note = noteDecision(root, 'revised', id, title.trim(), { now });
  if (note.said) process.stdout.write(`${note.said}\n`);
  else process.stderr.write(`ACTION REQUIRED: the revise is stored, but the anchor note for ${id} is missing (${note.sessionError}). Run: t session "revised ${id}: ${title.trim()}"\n`);
}
