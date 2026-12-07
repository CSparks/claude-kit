// question-clause-grounding — does the TEXT of a questionnaire restate a clause a decision already ruled (KIT-T1215)?
// The label matcher (question-grounding.mjs) judges option labels against titles; a question body or option description
// that restates a ruled clause passed it. Here each text unit (the question, one option description) is cut to the same
// word stems and compared with each Decision clause of the store's decisions. Each stem is weighted by rarity over every clause
// of the store (ln(1 + clauses / clauses holding the stem) / ln(1 + clauses): 1 for a stem in one clause, near 0 for one in all,
// so the score reads the same in a small and a large store); a clause is a restatement when it shares GROUNDED_CLAUSE_SHARED
// stems with one unit, at least one of them rare (in no more than GROUNDED_CLAUSE_RARE_SHARE of the clauses), and the weights
// sum to GROUNDED_CLAUSE_SCORE: common stems (project, kit, group, scene, song) alone never restate a ruling. Units are judged
// one by one (each sentence of the question, each option description): pooled, a long questionnaire shares stems with most
// clauses (KIT-T1451). A restatement also shares a run of GROUNDED_CLAUSE_PHRASE consecutive words with the clause (shared-run.mjs),
// and the score bar grows with a unit longer than GROUNDED_CLAUSE_LONG_STEMS stems.
// Generic engineering stems (generic-stems.mjs: check, run, work, time, usage) are never in a stem set (KIT-T1431), and a
// restatement holds GROUNDED_CLAUSE_MIN_RARE distinct rare stems.
// The decision id must be cited in the questionnaire text (an `[options-checked: ...]` tag included) or the readable turn
// prose; a tag clears only the decisions it names (KIT-T1457).
//
//   decisionClauses(text)                    -> [string] the numbered clauses (1)..(n) of the `**Decision:**` paragraph, or its sentences
//   numberedClauses(text)                    -> [{ n, clause }] the same clauses with their own numbers
//   indexClauses(docs)                       -> the decision clauses with their stems, the stem weight and the rarity test; a clause whose
//                                               number a doc lists in `replaced` (store-docs.mjs) is left out (KIT-T1798)
//   clauseMatches(docs, text, index?, bar?)  -> [{ id, kind, title, clause, shared, stems, rare, score }] best clause per decision, highest score first; bar = CLAUSE_BAR
//   clauseMisses(docs, questions, cited, bar?) -> clauseMatches of each text unit whose decision id `cited` never names
//   questionRestatementTexts(question)       -> the question and each option description (labels stay with the label matcher)
//   nearestDecisions(docs, question, cited?) -> [{ id, title, clause, stems, score }] the NEAREST_PER_QUESTION decisions nearest one question by wording
//   closestDecisions(docs, questions, cited?) -> nearestDecisions of every question, one entry per decision with its question headers
// A wording match is no proof: a ruling worded differently (meter against time signature) never reaches the restatement bar, so
// the nearest list is context the gate prints beside a pass, never a block (KIT-T1793).

import {
  GROUNDED_CLAUSE_MIN_RARE, GROUNDED_CLAUSE_PER_QUESTION, GROUNDED_CLAUSE_RARE_MIN_DF, GROUNDED_CLAUSE_RARE_SHARE, GROUNDED_CLAUSE_SCORE,
  GROUNDED_CLAUSE_PHRASE, GROUNDED_CLAUSE_SHARED, GROUNDED_CLAUSE_LONG_STEMS, NEAREST_PER_QUESTION, NEAREST_TITLES_PER_QUESTION,
} from './question-checks.mjs';
import { foldedStems, optionStems } from './question-grounding.mjs';
import { stemRarity } from './stem-rarity.mjs';
import { longestSharedRun } from './shared-run.mjs';
import { ID_CITE_SRC } from './ids.mjs';

const DECISION_PARAGRAPH = /\*\*Decision:\*\*([\s\S]*?)(?=\n\s*\*\*[A-Za-z][\w -]*:\*\*|$)/i;
const NUMBER_IN_BRACKETS = /\((\d+)\)/g;
const BEFORE_CLAUSE = /(?:[.;:!?,)]|\n)$/;
const SENTENCE_BREAK = /(?<=[.;])\s+/;
const CITE = new RegExp(ID_CITE_SRC, 'g');

const tidy = (p) => p.replace(/\s+/g, ' ').trim();

// The numbers that start a clause: at the start of the text or after the end of a sentence, a clause or a line, and the next
// number of the run. "clause (3) of GG-D083" and "supersedes GG-D109 (2)" inside a sentence are references, never clauses.
function clauseStarts(body) {
  const starts = [];
  for (const m of body.matchAll(NUMBER_IN_BRACKETS)) {
    const before = body.slice(0, m.index).trimEnd();
    const n = Number(m[1]);
    const startsClause = (!before || BEFORE_CLAUSE.test(before) || /\n\s*$/.test(body.slice(0, m.index))) && (!starts.length || n === starts.at(-1).n + 1);
    if (startsClause) starts.push({ n, from: m.index, to: m.index + m[0].length });
  }
  return starts;
}

// [{ n, clause }]: a numbered paragraph keeps each clause's own number (text before the first number is clause 0), an
// unnumbered one counts its sentences from 1.
export function numberedClauses(text) {
  const body = DECISION_PARAGRAPH.exec(String(text))?.[1];
  if (!body) return [];
  const starts = clauseStarts(body);
  if (!starts.length) return body.split(SENTENCE_BREAK).map((p, i) => ({ n: i + 1, clause: tidy(p) })).filter((c) => c.clause);
  const found = [{ n: 0, clause: tidy(body.slice(0, starts[0].from)) }];
  starts.forEach((s, i) => found.push({ n: s.n, clause: tidy(body.slice(s.to, starts[i + 1]?.from ?? body.length)) }));
  return found.filter((c) => c.clause);
}

export const decisionClauses = (text) => numberedClauses(text).map((c) => c.clause);

const QUESTION_SENTENCE_BREAK = /(?<=[.;?!])\s+/;
const sentences = (text) => String(text ?? '').split(QUESTION_SENTENCE_BREAK).map((s) => s.trim()).filter(Boolean);

// A long question is a summary of many sentences; pooled it shares loose words with most clauses, so each sentence is a unit.
export const questionRestatementTexts = (q) => [...sentences(q?.question), ...(Array.isArray(q?.options) ? q.options.map((o) => o?.description) : [])].filter(Boolean);

const SCORE_DIGITS = 2;

export function indexClauses(docs, stemsOf = optionStems) {
  const clauses = [];
  for (const d of docs.filter((x) => x.kind === 'decision')) {
    const replaced = new Set(d.replaced || []);
    for (const { n, clause } of numberedClauses(d.text)) {
      if (!replaced.has(n)) clauses.push({ id: d.id, kind: d.kind, title: d.title, clause, stems: stemsOf(clause) });
    }
  }
  const { weight, isRare } = stemRarity(clauses.map((c) => c.stems), { share: GROUNDED_CLAUSE_RARE_SHARE, minDf: GROUNDED_CLAUSE_RARE_MIN_DF });
  return { clauses, weight, isRare };
}

function sharedWeight(index, wanted, c) {
  const stems = [...wanted].filter((s) => c.stems.has(s));
  return { stems, score: stems.reduce((sum, s) => sum + index.weight(s), 0) };
}

function scoreClause(index, wanted, c, text) {
  const { stems, score } = sharedWeight(index, wanted, c);
  return { ...c, stems, rare: stems.filter(index.isRare), score: Number(score.toFixed(SCORE_DIGITS)), size: wanted.size, text };
}

export const CLAUSE_BAR = { minRare: GROUNDED_CLAUSE_MIN_RARE, score: GROUNDED_CLAUSE_SCORE, phrase: GROUNDED_CLAUSE_PHRASE };

// A unit of many stems shares more by chance: past GROUNDED_CLAUSE_LONG_STEMS the score bar grows with its length.
const lengthFactor = (size) => Math.max(1, size / GROUNDED_CLAUSE_LONG_STEMS);

const restates = (m, bar) => m.stems.length >= GROUNDED_CLAUSE_SHARED && m.rare.length >= bar.minRare && m.score >= bar.score * lengthFactor(m.size)
  && (!bar.phrase || longestSharedRun(m.text, m.clause) >= bar.phrase);

export function clauseMatches(docs, text, index = indexClauses(docs), bar = CLAUSE_BAR) {
  const wanted = optionStems(text);
  if (wanted.size < GROUNDED_CLAUSE_SHARED) return [];
  const best = new Map();
  for (const c of index.clauses) {
    const m = scoreClause(index, wanted, c, text);
    if (restates(m, bar) && m.score > (best.get(m.id)?.score ?? 0)) best.set(m.id, m);
  }
  return [...best.values()]
    .map(({ id, kind, title, clause, stems, rare, score }) => ({ id, kind, title, clause, shared: stems.length, stems, rare, score }))
    .sort((a, b) => b.score - a.score || b.id.localeCompare(a.id))
    .slice(0, GROUNDED_CLAUSE_PER_QUESTION);
}

// The decisions nearest ONE question by wording, for a ruling that says what the question asks in other words (meter for
// time signature) and so never reaches the restatement bar. Each text unit of the question gives every decision the score of
// its best clause; the decision's score is the sum over the units, so a ruling the whole question touches outranks one a single
// sentence does. The clause shown is the one that was best for the most weight. A decision the text already cites is skipped.
// The first NEAREST_PER_QUESTION carry their clause (tier "clause"), the next NEAREST_TITLES_PER_QUESTION their title only (tier
// "title"): past the first few the scores sit on a plateau of shared common words, where a title is the cheap line to read.
const foldedIndex = (docs) => indexClauses(docs, foldedStems);
const tierOf = (rank) => (rank < NEAREST_PER_QUESTION ? 'clause' : 'title');

export const nearestDecisions = (docs, question, cited = '', index = foldedIndex(docs)) => rankedDecisions(docs, question, cited, index)
  .slice(0, NEAREST_PER_QUESTION + NEAREST_TITLES_PER_QUESTION).map((m, rank) => ({ ...m, tier: tierOf(rank) }));

export function rankedDecisions(docs, question, cited = '', index = foldedIndex(docs)) {
  const named = new Set(String(cited).match(CITE) || []);
  const clauses = index.clauses.filter((c) => !named.has(c.id)).map((c) => ({ c, won: 0, stems: new Set() }));
  const scoreOf = new Map();
  for (const wanted of questionRestatementTexts(question).map(foldedStems)) {
    const best = new Map();
    for (const row of clauses) {
      const { stems, score } = sharedWeight(index, wanted, row.c);
      if (score > (best.get(row.c.id)?.score ?? 0)) best.set(row.c.id, { row, score, stems });
    }
    for (const [id, { row, score, stems }] of best) {
      row.won += score;
      stems.forEach((s) => row.stems.add(s));
      scoreOf.set(id, (scoreOf.get(id) ?? 0) + score);
    }
  }
  const shown = new Map();
  for (const row of clauses) if (row.won > (shown.get(row.c.id)?.won ?? 0)) shown.set(row.c.id, row);
  return [...shown.values()]
    .map((row) => ({ id: row.c.id, title: row.c.title, clause: row.c.clause, stems: [...row.stems].sort((a, b) => index.weight(b) - index.weight(a)), score: Number(scoreOf.get(row.c.id).toFixed(SCORE_DIGITS)) }))
    .filter((m) => m.score >= GROUNDED_CLAUSE_SCORE)
    .sort((a, b) => b.score - a.score || b.id.localeCompare(a.id));
}

const leadEntry = (a, b) => (a.tier !== b.tier ? [a, b].find((x) => x.tier === 'clause') : [a, b].reduce((x, y) => (y.score > x.score ? y : x)));

// nearestDecisions of every question, one entry per decision (its best score, its clause tier when any question gives it one)
// with the headers of the questions it is nearest to.
export function closestDecisions(docs, questions, cited = '') {
  const index = foldedIndex(docs);
  const merged = new Map();
  for (const q of Array.isArray(questions) ? questions : []) {
    for (const m of nearestDecisions(docs, q, cited, index)) {
      const seen = merged.get(m.id);
      merged.set(m.id, { ...(seen ? leadEntry(seen, m) : m), score: Math.max(m.score, seen?.score ?? 0), headers: [...(seen?.headers ?? []), q?.header].filter(Boolean) });
    }
  }
  return [...merged.values()].sort((a, b) => b.score - a.score || b.id.localeCompare(a.id));
}

export function clauseMisses(docs, questions, cited, bar = CLAUSE_BAR) {
  const named = new Set(String(cited).match(CITE) || []);
  const misses = new Map();
  const index = indexClauses(docs);
  for (const q of Array.isArray(questions) ? questions : []) {
    for (const text of questionRestatementTexts(q)) {
      for (const m of clauseMatches(docs, text, index, bar)) {
        if (!named.has(m.id) && !misses.has(m.id)) misses.set(m.id, m);
      }
    }
  }
  return [...misses.values()];
}
