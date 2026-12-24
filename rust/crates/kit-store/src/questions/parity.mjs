// Runs the JavaScript originals over the cases the Rust tests of this folder send on stdin: [[name, args], ...], and prints
// one result per case. Read by tests.rs; never part of a hook.

import { readFileSync } from 'node:fs';
import { stemRarity } from '../../../../../hooks/lib/stem-rarity.mjs';
import { briefProblems, BRIEF_RULE } from '../../../../../hooks/lib/question-brief.mjs';
import { offTopicLines, summaryOnlyProblem, summaryOnlyAuditMessage } from '../../../../../hooks/lib/question-summary-only.mjs';
import { billOfWorkLines, openNotice, kitTicketNotice } from '../../../../../hooks/lib/bill-of-work.mjs';
import { optionStems, foldedStems, groundingMisses } from '../../../../../hooks/lib/question-grounding.mjs';
import { GENERIC_STEMS } from '../../../../../hooks/lib/generic-stems.mjs';
import { askedEntries, resolutionText, questionText, isOpenQuestion, questionMatches, stampAsk } from '../../../../../scripts/question-asks.mjs';
import { retiredFrom, staleCitations } from '../../../../../scripts/contract-rules/superseded-citations.mjs';
import { openingOk, uatStatus, orientLine, dueLine, stopCheck } from '../../../../../hooks/lib/uat-day.mjs';
import { questionsKey, summaryShownAsText, shownNote, recordSummary } from '../../../../../hooks/lib/summary-drafts.mjs';
import { orphanLines, projectSlug } from '../../../../../hooks/orphan-shells.mjs';
import { sameTree, rowSharesTree } from '../../../../../hooks/dispatch-target.mjs';
import { readQueued } from '../../../../../hooks/lib/queued-dispatch.mjs';
import { stopPatterns } from '../../../../../scripts/runtime-publish-guard.mjs';
import { pendingFilings } from '../../../../../hooks/lib/process-failure-filings.mjs';

const cases = {
  rarity: (sets, share, minDf, stems, scale) => {
    const r = stemRarity(sets.map((s) => new Set(s)), { share, minDf });
    return stems.map((s) => [Math.round(r.weight(s) * scale), r.isRare(s)]);
  },
  briefRule: () => BRIEF_RULE,
  brief: (prose, narrationOnly) => briefProblems(prose, { narrationOnly }),
  offTopic: (text) => [offTopicLines(text), summaryOnlyProblem(text)],
  audit: (lines, note) => summaryOnlyAuditMessage(lines, note),
  bill: (facts, context) => [billOfWorkLines(), openNotice(facts, context), kitTicketNotice(facts, context)],
  stems: (text) => [[...optionStems(text)], [...foldedStems(text)]],
  generic: () => [...GENERIC_STEMS],
  grounding: (docs, questions, cited) => groundingMisses(docs, questions, cited),
  asks: (text, asked, id) => [askedEntries(text), resolutionText(text), questionText(text), isOpenQuestion(text), questionMatches(asked, text, id)],
  stampAsk: (text, session, now) => stampAsk(text, session, now),
  stale: (entries, text, exempt) => {
    const retired = retiredFrom(entries);
    return [[...retired], staleCitations(text, retired, Object.fromEntries(exempt.map((id) => [id, 'kept'])))];
  },
  opening: (reply) => openingOk(reply),
  uat: (root, now) => {
    const s = uatStatus(root, now);
    return [s && [s.last, s.workMs, s.over], orientLine(root, now), dueLine(root, now), stopCheck(root, { reply: 'done', nowMs: now, footer: 'foot' })];
  },
  drafts: (questions, summary, blocks) => [questionsKey(questions), summaryShownAsText(summary, blocks), shownNote(summary)],
    recordSummary: (questions, summary, now) => recordSummary(questions, summary, now),
  orphanLines: (rows) => orphanLines(rows),
  slug: (root) => projectSlug(root),
  tree: (a, b, row) => [sameTree(a, b), rowSharesTree(row, b)],
  stopPatterns: (dirs, platform) => stopPatterns(dirs, platform),
  queued: (root) => readQueued(root),
  filings: (session) => pendingFilings(session),
};

const results = JSON.parse(readFileSync(0, 'utf8')).map(([name, args]) => cases[name](...args));
process.stdout.write(JSON.stringify(results));
