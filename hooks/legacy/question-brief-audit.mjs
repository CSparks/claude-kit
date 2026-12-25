#!/usr/bin/env node
// PostToolUse (AskUserQuestion|request_user_input) and Stop — the after-the-call audit of the summary above a
// questionnaire (KIT-D153, KIT-D152, KIT-D129). Check id question-brief; fails open on any error.
//
// PostToolUse  the call is on disk: judge the prose before it; a thin summary is reported as additionalContext
//              (exit 0, an advisory line, never an error). A call whose entry is not in the transcript is left for Stop.
// Stop         the backstop: every questionnaire of this turn not yet audited is judged; a thin one blocks the stop
//              with the same message. Silent when PostToolUse already audited every call.
// A summary that is missing, under the bar or stored only as a narration copy is a process failure (KIT-D182): it is filed in the kit store
// (scripts/kit-bug.mjs fileProcessFailure, one ticket per session) and the report names the filing; a narration-only case is a
// recurrence line on the ticket that anchors BRIEF_NARRATION_RECURRENCE (KIT-T1747), a new ticket only when none does.
//
// The same audit reads the summary for an offer to accept a wait over 60 seconds (lib/question-wait-audit.mjs, check id question-wait),
// for a bundling option label whose parts the summary does not name (blocks the Stop backstop), and for terms of art no sentence
// of the summary mentions (an advisory only: never blocks, never recorded) (lib/question-explain-audit.mjs, check id question-bundle).
// Text above the call that reports on the work instead of the decision (a refusal, a slip, a triage verdict, a receipt) is reported
// and filed as a process failure, never blocking (lib/question-summary-only.mjs, check id question-summary-only, KIT-D204).
// Each audited call is recorded (lib/question-audits.mjs) so it is judged once and orient can show repeat offenders.

import { payload, gitRoot, pathExcluded, projectName } from '../lib.mjs';
import { fileProcessFailure } from '../../scripts/kit-bug.mjs';
import { auditQuestionnaire, auditMessage, narrationOnly } from './lib/question-audit.mjs';
import { auditedCalls, recordAudit } from './lib/question-audits.mjs';
import { turnCalls } from '../lib/turn-text.mjs';
import { checkFault } from '../lib/check-fault.mjs';
import { BRIEF_CHECK, BRIEF_NARRATION_RECURRENCE, BUNDLE_CHECK, SUMMARY_ONLY_CHECK, WAIT_CHECK } from '../lib/question-checks.mjs';
import { offTopicLines, summaryOnlyAuditMessage } from '../lib/question-summary-only.mjs';
import { summaryWaitOffers, waitAuditMessage } from '../lib/question-wait-audit.mjs';
import { bundleAuditMessage, summaryBundleProblems, summaryTermWarnings, termDocs, termWarningMessage } from '../lib/question-explain-audit.mjs';

const TOOLS = new Set(['AskUserQuestion', 'request_user_input']);
const enabled = (root, check) => !root || !pathExcluded(root, check, root);

function audited(p, root, calls) {
  const done = auditedCalls();
  const results = [];
  for (const call of calls.filter((c) => !c.denied && !done.has(c.id))) {
    const audit = auditQuestionnaire(p.transcript_path, call);
    if (!audit) continue;
    const offers = enabled(root, WAIT_CHECK) ? summaryWaitOffers(audit.turn, call) : [];
    const explained = enabled(root, BUNDLE_CHECK) && !audit.problems.length && !audit.narrationAccepted;
    const bundles = explained ? summaryBundleProblems(audit.turn.prose, call.input.questions) : [];
    const terms = explained ? summaryTermWarnings(audit.turn.prose, call.input.questions, termDocs(root)) : [];
    const offTopic = enabled(root, SUMMARY_ONLY_CHECK) ? offTopicLines(audit.turn.prose) : [];
    recordAudit({ session: p.session_id, project: projectName(root), call: call.id, parts: [...audit.problems.map((x) => x.part), ...(offers.length ? [WAIT_CHECK] : []), ...(bundles.length ? [BUNDLE_CHECK] : [])] });
    if (audit.problems.length || offers.length || bundles.length || terms.length || offTopic.length) results.push({ call, audit, offers, bundles, terms, offTopic });
  }
  return results;
}

const blocking = (r) => r.audit.problems.length || r.offers.length || r.bundles.length;

const SHOWN_HEADER_CHARS = 120;

function filing(p, root, thin) {
  const project = projectName(root) || 'unknown project';
  const headers = thin.map((r) => r.call.input.questions.map((q) => q?.header || q?.question).filter(Boolean).join(' / ')).join('; ').slice(0, SHOWN_HEADER_CHARS);
  return fileProcessFailure({
    gate: BRIEF_CHECK,
    sessionId: p.session_id,
    title: `PROCESS FAILURE (${project}): a questionnaire reached the maintainer with no plain summary he could read above it ("${headers}")`,
    detail: `question-brief audit (KIT-D153, KIT-D182): ${thin.map((r) => `${r.audit.words} words in ${r.audit.turn.blocks.length} block(s), kinds ${r.audit.turn.blocks.map((b) => b.kind).join(',') || 'none'}`).join('; ')}`,
    project,
    recurrence: thin.every((r) => narrationOnly(r.audit.turn)) ? { key: BRIEF_NARRATION_RECURRENCE, text: recurrenceText(p, project, headers, thin) } : null,
  }).note;
}

const recurrenceText = (p, project, headers, thin) => `${project}, session ${p.session_id || 'nosession'}, questionnaire "${headers}", ${thin.map((r) => r.audit.words).join(' + ')} words stored as narration`;

function offTopicFiling(p, root, lines) {
  const project = projectName(root) || 'unknown project';
  return fileProcessFailure({
    gate: SUMMARY_ONLY_CHECK,
    sessionId: p.session_id,
    title: `PROCESS FAILURE (${project}): the message carrying a questionnaire reported on the work instead of only the decision (KIT-D204)`,
    detail: `question-summary-only audit: ${lines.join(' | ')}`,
    project,
  }).note;
}

function reportOf(p, root, found) {
  const thin = found.filter((r) => r.audit.problems.length);
  const offTopic = found.flatMap((r) => r.offTopic || []);
  return [
    thin.length ? auditMessage(thin, filing(p, root, thin)) : '',
    offTopic.length ? summaryOnlyAuditMessage(offTopic, offTopicFiling(p, root, offTopic)) : '',
    waitAuditMessage(found.filter((r) => r.offers.length)),
    bundleAuditMessage(found.flatMap((r) => r.bundles)),
    termWarningMessage([...new Set(found.flatMap((r) => r.terms))]),
  ].filter(Boolean).join('\n\n');
}

try {
  const p = await payload();
  const root = gitRoot();
  if (!p.transcript_path || (root && pathExcluded(root, BRIEF_CHECK, root))) process.exit(0);
  if (p.hook_event_name === 'Stop') {
    if (p.stop_hook_active) process.exit(0);
    const thin = audited(p, root, turnCalls(p.transcript_path, TOOLS)).filter(blocking);
    if (thin.length) {
      process.stderr.write(reportOf(p, root, thin));
      process.exit(2);
    }
  } else if (TOOLS.has(p.tool_name)) {
    const thin = audited(p, root, [{ id: p.tool_use_id, input: p.tool_input }]);
    if (thin.length) process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PostToolUse', additionalContext: reportOf(p, root, thin) } }));
  }
} catch (e) {
  checkFault('question-brief-audit', BRIEF_CHECK, e);
}
process.exit(0);
