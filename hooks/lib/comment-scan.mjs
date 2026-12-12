// Comment-prose scanner behind the pre-write comment gate and scripts/comment-sweep.mjs
// (KIT-T283, folding in the backstory check KIT-T207). Comments say what the code is and how to
// use it — never the conversation that produced it.
//
//   commentRuns(src, ext)            -> [{ start, length, text }]   consecutive comment lines; `length` counts prose only, not a fenced code example (KIT-T1920)
//   narrationHits(src, ext)          -> [{ line, why, text }]       backstory / discussion / ticket-history comments
//   commentStats(src, ext)           -> { comment, code, ratio, longest }
//
// Line numbers are 1-based. Supported: // families, # families, -- families and /* */ blocks.

import { extOf } from '../../scripts/tree-walk.mjs';
import { resolveUser } from '../../scripts/identity.mjs';

export const RUN_WARN = 6;
export const RUN_BLOCK = 20;
export const RATIO_WARN = 0.4;
export const RATIO_MIN_LINES = 40;

const SLASH = new Set('js jsx mjs cjs ts tsx rs go java c cc cpp cxx h hpp cs swift kt php css scss less vue svelte wgsl glsl rhai'.split(' '));
const HASH = new Set('py rb sh bash zsh yaml yml toml pl r'.split(' '));
const DASH = new Set('sql lua hs'.split(' '));
const BLOCK = new Set('js jsx mjs cjs ts tsx rs go java c cc cpp cxx h hpp cs swift kt php css scss less vue svelte sql'.split(' '));
const LICENSE = /copyright|licen[sc]e|spdx/i;
const FENCE = /^```/;

// The maintainer is a configured alias (scripts/identity.mjs), never a literal in this file.
const escapeRe = (w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const ALIAS = escapeRe(resolveUser().toLowerCase());
const WHO = `the maintainer|the user|${ALIAS}`;

const TICKET = String.raw`\b[A-Z][A-Z0-9]{1,5}-[TDQN]\d+\b`;
const TICKET_VERBS = 'moved|changed|added|removed|replaced|renamed|introduced|fixed|split|merged|dropped|deleted|rewrote|switched|made|turned|converted|extracted|reworked|refactored|broke|reverted|landed|shipped|redesigned';

const DATE = /\b20\d\d-\d\d-\d\d\b/g;
const CODE_SPAN_OR_LINK_TARGET = /`[^`]*`|\]\([^)]*\)/g;
const NAME_BEFORE = /(?:[/\\_.]|[A-Za-z0-9]-)$/;
const NAME_AFTER = /^(?:[/\\_]|\.[A-Za-z0-9]{1,6}\b|-[A-Za-z0-9])/;

// A date given as a value: after a result arrow, an assignment or an example word, optionally quoted (`f(d) -> '2026-01-31'`).
const VALUE_BEFORE = /(?:->|=>|=|\breturns?|\be\.g\.,?|\bfor example,?|\bsuch as)\s*["'“‘]?$/i;
// A line that says what happened stays a stamp whatever the date's form.
const HISTORY_WORDS = new RegExp(String.raw`\b(?:${TICKET_VERBS}|changed|tuned|rewritten|measured|updated|as of|since|until)\b`, 'i');

const lineAround = (text, at) => text.slice(text.lastIndexOf('\n', at) + 1, (text.indexOf('\n', at) + 1 || text.length + 1) - 1);

/**
 * True when a comment holds a date as a stamp. A date inside a path, a file name, a code span or a link target is a name; a
 * date given as an example value (VALUE_BEFORE) on a line that names no event (HISTORY_WORDS) is a value.
 */
function hasDatedStamp(text) {
  const plain = text.replace(CODE_SPAN_OR_LINK_TARGET, ' ');
  return [...plain.matchAll(DATE)].some((m) => {
    const before = plain.slice(0, m.index);
    if (NAME_BEFORE.test(before) || NAME_AFTER.test(plain.slice(m.index + m[0].length))) return false;
    return !(VALUE_BEFORE.test(before) && !HISTORY_WORDS.test(lineAround(plain, m.index)));
  });
}

const NARRATION = [
  [new RegExp(String.raw`\b(?:since|after|before)\s+${TICKET}|${TICKET}\s+(?:${TICKET_VERBS})\b|\b(?:was|were)\b[^.]{0,40}\b(?:in|by|under)\s+${TICKET}`), 'recounts ticket history (a bare id is the ceiling)'],
  [{ test: hasDatedStamp }, 'dated stamp (history belongs in git)'],
  [new RegExp(String.raw`\b(?:${WHO})\b[’']?s?\s+(?:said|says|asked|wants?|wanted|told|decided|noted|reported|prefers?|rule)\b`, 'i'), 'attributes the code to a conversation'],
  [new RegExp(String.raw`\((?:${ALIAS}|maintainer)\b|\b(?:${ALIAS}|maintainer)\s+20\d\d|\bper (?:${WHO})\b`, 'i'), 'maintainer attribution'],
  [/\b(?:said|says|asked|told|wrote)\s*[:,]?\s*["“]/i, 'quoted discussion'],
  [/\b(?:we|i)\s+(?:discussed|decided|agreed|talked|used to|previously|originally)\b/i, 'narrates a decision process'],
  [/\bas (?:discussed|agreed)\b|\bin this (?:session|conversation|chat|thread)\b|\bearlier (?:today|this session)\b/i, 'refers to the conversation'],
  [/\b(?:damn|shit|fuck\w*|crap|wtf)\b/i, 'profanity'],
];

function prefixesFor(ext) {
  return { slash: SLASH.has(ext), hash: HASH.has(ext), dash: DASH.has(ext), block: BLOCK.has(ext) };
}

/** [{ line, text, isComment }] per source line; text has comment markers stripped. */
function classify(src, ext) {
  const p = prefixesFor(ext);
  const rows = [];
  let inBlock = false;
  src.split('\n').forEach((raw, i) => {
    const t = raw.trim();
    const line = i + 1;
    if (inBlock) {
      if (t.includes('*/')) inBlock = false;
      rows.push({ line, isComment: true, text: t.replace(/^\*+\s?|\*\/\s*$/g, '').trim() });
      return;
    }
    if (p.block && t.startsWith('/*')) {
      inBlock = !t.includes('*/');
      rows.push({ line, isComment: true, text: t.replace(/^\/\*+!?\s?|\*\/\s*$/g, '').trim() });
      return;
    }
    const marked = (p.slash && t.startsWith('//')) || (p.hash && t.startsWith('#') && !t.startsWith('#!') && !(ext === 'rs')) || (p.dash && t.startsWith('--'));
    rows.push({ line, isComment: !!marked, text: marked ? t.replace(/^(?:\/\/[/!]?|#+|--)\s?/, '') : t });
  });
  return markFences(rows);
}

/** Flags the fence lines of a code example inside a comment, and the lines between them, as `fenced`. */
function markFences(rows) {
  let open = false;
  for (const r of rows) {
    if (!r.isComment) { open = false; continue; }
    const fence = FENCE.test(r.text);
    r.fenced = open || fence;
    if (fence) open = !open;
  }
  return rows;
}

export function commentRuns(src, ext) {
  const runs = [];
  let cur = null;
  for (const r of classify(src, ext)) {
    if (r.isComment) {
      if (!cur) cur = { start: r.line, length: 0, text: [] };
      if (!r.fenced) cur.length++;
      cur.text.push(r.text);
    } else if (cur) { runs.push({ start: cur.start, length: cur.length, text: cur.text.join('\n') }); cur = null; }
  }
  if (cur) runs.push({ start: cur.start, length: cur.length, text: cur.text.join('\n') });
  return runs.filter((r) => !(r.start === 1 && LICENSE.test(r.text)));
}

export function narrationHits(src, ext) {
  const out = [];
  for (const r of classify(src, ext)) {
    if (!r.isComment || !r.text) continue;
    for (const [re, why] of NARRATION) {
      if (re.test(r.text)) { out.push({ line: r.line, why, text: r.text.slice(0, 100) }); break; }
    }
  }
  return out;
}

export function commentStats(src, ext) {
  const rows = classify(src, ext).filter((r) => r.text || r.isComment);
  const comment = rows.filter((r) => r.isComment).length;
  const code = rows.length - comment;
  const longest = commentRuns(src, ext).reduce((m, r) => Math.max(m, r.length), 0);
  return { comment, code, ratio: rows.length ? comment / rows.length : 0, longest };
}
