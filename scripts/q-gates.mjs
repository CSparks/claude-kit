// q-gates.mjs — `q gates [<gate>]`: every requirement and exact tag form of a gated tool, read from the gate code
// (hooks/lib/gate-protocol.mjs), so a session reads the protocol before its first call (KIT-T898, KIT-D147).
// The conformance row names the test of the checkout at `root` (the cwd by default). Returns the process exit code.
//   q gates question --draft <file.json> [--root <project dir>]   (q's own --root flag)   dry run of EVERY questionnaire gate on a draft (KIT-T1451): all failures at once, each with its fix;
//     the draft is { "summary": "<the text above the call>", "questions": [...] }; the questions array alone is read, and refused
//     for its missing summary wherever the live call would be. Exit 2 when a gate refuses.
//     A pass keeps the summary so the live call shows it to the maintainer (lib/summary-drafts.mjs); a refusal writes
//     <draft>.fixed.json with the moves lib/question-skeleton.mjs can make (KIT-T1875).
//     The gates run in the current directory (or --root), as the live hook runs in the session's: the run prints the project store it judged,
//     or, in a directory with none, that the grounding check was skipped, as the live gate reads nothing there (KIT-T1700, KIT-T1730).
//   q gates question --check "<label>" ["<label>" ...]   dry run of the question-grounded gate (KIT-T1101): per label,
//     the decisions and open tickets the gate's own matcher finds, so the citations are written before the call.
//   q gates question --check-text "<question text>" [...]   dry run of the clause rule (KIT-T1215): per text, the
//     decisions whose Decision clause the text restates, with the clause, its score and the rare stems matched.
//   q gates reply --draft <reply.txt> [--transcript <file>]   dry run of every Stop check of a closing reply (KIT-T1733)
//   q gates agent --draft <file.json>   dry run of every dispatch check of an Agent call, with the paste-ready difficulty tag (KIT-T1733)
//     both in q-gates-dry.mjs; exit 2 when a gate refuses.

import { readFileSync, statSync, writeFileSync } from 'node:fs';
import { draftStore } from '../hooks/lib/draft-store.mjs';
import { fixedQuestions } from '../hooks/lib/question-skeleton.mjs';
import { SUMMARY_TTL_MS, recordSummary, summaryStoreAvailable } from '../hooks/lib/summary-drafts.mjs';
import { gitRoot, pathExcluded } from '../hooks/lib.mjs';
import { KEPT_SUMMARY_FIX } from '../hooks/lib/question-summary-kept.mjs';
import { gateNames, gateText } from '../hooks/lib/gate-protocol.mjs';
import { consolidatedBlock, runQuestionGates } from '../hooks/lib/question-gates-run.mjs';
import { summaryOnlyProblem } from '../hooks/lib/question-summary-only.mjs';
import { briefProblems } from '../hooks/lib/question-brief.mjs';
import { summaryWaitOffers, waitAuditMessage } from '../hooks/lib/question-wait-audit.mjs';
import { bundleAuditMessage, summaryBundleProblems, summaryTermWarnings, termDocs, termWarningMessage } from '../hooks/lib/question-explain-audit.mjs';
import { groundingMatches } from '../hooks/lib/question-grounding.mjs';
import { clauseMatches } from '../hooks/lib/question-clause-grounding.mjs';
import { GROUNDED_CLAUSE_SCORE, GROUNDED_CLAUSE_SHOWN, SUMMARY_KEPT_CHECK } from '../hooks/lib/question-checks.mjs';
import { storeDocs } from '../hooks/lib/store-docs.mjs';
import { agentDraft, replyDraft, transcriptArg } from './q-gates-dry.mjs';

const DRAFT_FLAG = '--draft';
const CHECK_FLAG = '--check';
const CHECK_TEXT_FLAG = '--check-text';
const MAX_TITLE_SHOWN = 90;

function checkLabels(labels, root, { out, err }) {
  if (!labels.length) {
    err.write('q gates question --check: give at least one option label, e.g. q gates question --check "Share meshes across cells"\n');
    return 1;
  }
  const docs = storeDocs(root);
  for (const label of labels) {
    out.write(`${label}\n`);
    const matches = groundingMatches(docs, label);
    if (!matches.length) out.write('  none: the gate finds no decision or open ticket for this label\n');
    for (const m of matches) out.write(`  ${m.id} (${m.kind}) "${m.title.slice(0, MAX_TITLE_SHOWN)}"\n`);
  }
  return 0;
}

function checkTexts(texts, root, { out, err }) {
  if (!texts.length) {
    err.write('q gates question --check-text: give the question text, e.g. q gates question --check-text "Should a scene render read the Song tempo?"\n');
    return 1;
  }
  const docs = storeDocs(root);
  for (const text of texts) {
    out.write(`${text}\n`);
    const matches = clauseMatches(docs, text);
    if (!matches.length) out.write('  none: no decision clause shares enough words with this text\n');
    for (const m of matches) {
      out.write(`  ${m.id} (decision) "${m.title.slice(0, MAX_TITLE_SHOWN)}"\n    clause: "${m.clause.slice(0, GROUNDED_CLAUSE_SHOWN)}"\n    score ${m.score} (gate blocks at ${GROUNDED_CLAUSE_SCORE}), rare stems: ${m.rare.join(', ')}; all matched: ${m.stems.join(', ')}\n`);
    }
  }
  return 0;
}

const DRY_RUNS = {
  question: { usage: 'q gates question --draft <file.json>', run: (file, { cwd, out, err }) => checkDraft(file, cwd, { out, err }) },
  reply: { usage: 'q gates reply --draft <reply.txt> [--transcript <file>]', run: replyDraft },
  agent: { usage: 'q gates agent --draft <file.json>', run: agentDraft },
};

const MINUTE_MS = 60000;
const FIXED_SUFFIX = '.fixed.json';

// The refused draft with the moves question-skeleton makes, written beside it; nothing is written when there is none.
function writeSkeleton(file, draft, questions, out) {
  const { questions: fixed, changes } = fixedQuestions(questions);
  if (!changes.length) return;
  const target = `${String(file).replace(/\.json$/i, '')}${FIXED_SUFFIX}`;
  writeFileSync(target, `${JSON.stringify(Array.isArray(draft) ? fixed : { ...draft, questions: fixed }, null, 2)}\n`);
  out.write(`\nSKELETON: ${target} holds the draft with these fixes made; the other failures above are still the writer's:\n${changes.map((c) => `  ${c}`).join('\n')}\n`);
}

const SUMMARY_FIX ='write 40+ words of plain summary in the SAME message as the AskUserQuestion call, directly above it (no tool call between): what is being decided, what each option does and costs, your recommendation';

// True where the live hook demands a kept summary: a private folder can keep one and the project does not exclude the check.
function summaryRequired(dir) {
  const root = gitRoot(dir);
  return summaryStoreAvailable() && !(root && pathExcluded(root, SUMMARY_KEPT_CHECK, root));
}

// The dry run of every PreToolUse questionnaire gate on a draft (KIT-T1451): the same gates the hook runs, every failure at
// once. The draft is `{ "summary": "<the text you will write above the call>", "questions": [...] }` or the questions array alone.
async function checkDraft(file, dir, { out, err }) {
  let draft;
  try {
    draft = JSON.parse(readFileSync(file, 'utf8'));
  } catch (e) {
    err.write(`q gates question --draft: cannot read ${file} as JSON (${e.message}). Give a file of { "summary": "...", "questions": [ { header, question, options: [{ label, description }] } ] }\n`);
    return 1;
  }
  const questions = Array.isArray(draft) ? draft : draft?.questions;
  if (!Array.isArray(questions) || !questions.length) {
    err.write('q gates question --draft: the file holds no questions array\n');
    return 1;
  }
  const store = draftStore(dir);
  const { blocks, context } = await runQuestionGates({ hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', tool_input: { questions }, cwd: dir }, { cwd: dir });
  const summary = Array.isArray(draft) ? null : draft.summary;
  const notes = [];
  const unsummarised = summary === null || summary === undefined;
  if (unsummarised && summaryRequired(dir)) {
    blocks.push({ gate: SUMMARY_KEPT_CHECK, text: `the draft has no "summary", so this dry run keeps none and the live call is refused.\nFix: ${KEPT_SUMMARY_FIX}.` });
  }
  if (!unsummarised) {
    const problems = briefProblems(summary);
    if (problems.length) blocks.push({ gate: 'question-brief (summary above the call)', text: `${problems[0].wanted}\nFix: ${SUMMARY_FIX}.` });
    const offTopic = summaryOnlyProblem(summary);
    if (offTopic) blocks.push({ gate: 'question-summary-only (summary above the call)', text: offTopic });
    const offers = summaryWaitOffers({ prose: summary }, { input: { questions } });
    if (offers.length) blocks.push({ gate: 'question-wait (summary above the call)', text: waitAuditMessage([{ offers }]) });
    const bundles = summaryBundleProblems(summary, questions);
    if (bundles.length) blocks.push({ gate: 'question-bundle (summary above the call)', text: bundleAuditMessage(bundles) });
    notes.push(termWarningMessage(summaryTermWarnings(summary, questions, termDocs(store.found ? store.root : dir))));
  }
  const warnings = notes.filter(Boolean);
  out.write(`NOTE: ${store.found ? '' : 'question-grounded SKIPPED (not applicable): '}${store.text}\n`);
  if (blocks.length) {
    out.write(consolidatedBlock(blocks));
    for (const w of warnings) out.write(`\n${w}\n`);
    writeSkeleton(file, draft, questions, out);
    return 2;
  }
  out.write('PASS: every PreToolUse questionnaire gate accepts this draft.\n');
  for (const w of warnings) out.write(`WARN: ${w}\n`);
  if (unsummarised) out.write(`NOTE: the draft has no "summary", and none is required here. The audit after the call judges it: ${SUMMARY_FIX}.\n`);
  else if (!recordSummary(questions, summary)) out.write('NOTE: no private kit state folder could be made (lib/private-dir.mjs), so the summary is not kept: write it above the call.\n');
  else {
    out.write(`NOTE: the summary is kept for ${SUMMARY_TTL_MS / MINUTE_MS} minutes: the AskUserQuestion call with these same questions shows it to Chris above the dialog, whatever Claude Code stores of the prose above the call. Still write it above the call.\n`);
  }
  out.write('NOTE: question-ready (is the topic ready to ask) reads the live transcript and is not judged here.\n');
  for (const c of context) out.write(`\n${c}\n`);
  return 0;
}

export async function runGates(args, { out = process.stdout, err = process.stderr, root = process.cwd(), cwd = root } = {}) {
  const name = String(args[0] || '').toLowerCase();
  if (!name) {
    out.write(`gates: ${gateNames().join(', ')}\nq gates <gate> prints the requirements and accepted tag forms of one.\n`);
    return 0;
  }
  const text = gateText(name, { root });
  if (!text) {
    err.write(`q gates: unknown gate '${name}'. Gates: ${gateNames().join(', ')}\n`);
    return 1;
  }
  if (args[1] === DRAFT_FLAG) {
    const dryRun = DRY_RUNS[name];
    if (!dryRun) {
      err.write(`q gates: --draft is the dry run of ${Object.keys(DRY_RUNS).join(', ')}: ${Object.values(DRY_RUNS).map((d) => d.usage).join('; ')}\n`);
      return 1;
    }
    const [, , file] = args;
    if (!file) {
      err.write(`q gates ${name} --draft: give the draft file, e.g. ${dryRun.usage}\n`);
      return 1;
    }
    // A gate that cannot start reads as a pass, so a directory no process can run in is refused first.
    if (!statSync(cwd, { throwIfNoEntry: false })?.isDirectory()) {
      err.write(`q gates ${name} --draft: ${cwd} is not a directory, so no gate can run there\n`);
      return 1;
    }
    return dryRun.run(file, { cwd, transcript: transcriptArg(args), out, err });
  }
  if (args[1] === CHECK_FLAG || args[1] === CHECK_TEXT_FLAG) {
    if (name !== 'question') {
      err.write(`q gates: ${args[1]} is the dry run of the question gate: q gates question ${args[1]} "<${args[1] === CHECK_FLAG ? 'label' : 'question text'}>"\n`);
      return 1;
    }
    return (args[1] === CHECK_FLAG ? checkLabels : checkTexts)(args.slice(2), root, { out, err });
  }
  out.write(text);
  return 0;
}
