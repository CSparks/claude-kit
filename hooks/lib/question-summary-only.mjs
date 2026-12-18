// question-summary-only — the text in the message carrying a questionnaire holds only what that questionnaire decides (KIT-D204):
// what is decided, what each option does and costs, the recommendation. A report about Claude's own work there (a refused or
// blocked attempt, a process slip, a triage verdict, a kit bug filed, a commit or runtime receipt) is refused; it waits for the
// first reply after the dialog. A choice ABOUT gates is not a report: a report is told in the past tense or in the kit's triage words.
//
//   offTopicLines(text)        -> the sentences of `text` that report on the work instead of the decision, clipped
//   SUMMARY_ONLY_RULE          -> the rule as one line, for the refusal and `q gates question`
//   summaryOnlyProblem(text)   -> the refusal text for a summary, or '' when every sentence is about the decision
//   summaryOnlyAuditMessage(lines, filingNote?) -> the after-the-call report (question-brief-audit.mjs)

const SHOWN_CHARS = 160;

const REPORTS = [
  /\b(?:was|were|got|has been|had been|been)\s+(?:refused|blocked|rejected)\b/i,
  /\b(?:gate|hook|check)s?\s+(?:refused|blocked|stopped|rejected)\b/i,
  /\bbefore it reached (?:you|Chris|him)\b/i,
  /\b(?:slip|mistake|failure|error)s?\s+(?:of mine|on my (?:side|part))\b/i,
  /\bmy (?:own )?(?:process )?(?:slip|mistake|process failure)\b/i,
  /\bprocess slip\b/i,
  /\b(?:PROCESS FAILURE|KIT BUG|KNOWN KIT BUG|GATE TOO STRICT)\b/,
  /\b(?:gate too strict|block triage)\b/i,
  /\b(?:filed|ticketed|captured|logged)\b[^.]{0,40}\bkit bug\b/i,
  /\bkit bug\b[^.]{0,30}\b(?:filed|ticketed|dispatched)\b/i,
];
const SHA = /\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}\b/;
// A sha cited as evidence ("commit 5953e05f makes Shift add ...") is about the decision; one beside a landing verb is a receipt.
const LANDING = /\b(?:committed|landed|pushed|published|merged)\b/i;

const sentences = (text) => String(text || '').split(/(?<=[.!?])\s+|\n+/).map((s) => s.trim()).filter(Boolean);
const reports = (s) => REPORTS.some((re) => re.test(s)) || (SHA.test(s) && LANDING.test(s));

export const offTopicLines = (text) => sentences(text).filter(reports).map((s) => (s.length > SHOWN_CHARS ? `${s.slice(0, SHOWN_CHARS - 1)}…` : s));

export const SUMMARY_ONLY_RULE = 'the message carrying a questionnaire holds only what is decided, what each option does and costs, and the recommendation (KIT-D204): no block triage, refusal or process-slip note, hook or gate report, kit bug, landing receipt or status of other work; an owed triage or receipt goes in the first reply after the dialog';

/** The after-the-call report: the questionnaire already reached Chris with these sentences in its message. */
export const summaryOnlyAuditMessage = (lines, filingNote = '') => [
  `PROCESS FAILURE. Question-summary-only audit (KIT-D204): the message carrying the questionnaire reported on the work, not only the decision: ${SUMMARY_ONLY_RULE}.`,
  ...lines.map((s) => `  - "${s}"`),
  'Do not repeat it above any questionnaire; if the report is still owed, give it in the first reply after his answer.',
  ...(filingNote ? [filingNote] : []),
].join('\n');

export function summaryOnlyProblem(text) {
  const found = offTopicLines(text);
  if (!found.length) return '';
  return [
    `The summary reports on the work instead of the decision: ${SUMMARY_ONLY_RULE}.`,
    ...found.map((s) => `  - "${s}"`),
    'Fix: delete those sentences from the summary (the draft "summary" and the text above the call) and resend with the decision summary and nothing else.',
  ].join('\n');
}
