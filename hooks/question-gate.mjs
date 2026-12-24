#!/usr/bin/env node
// PreToolUse (AskUserQuestion|request_user_input) — enforce the host-native
// recommendation-placement contract on a
// questionnaire BEFORE it reaches the maintainer (KIT-T086). exit 2 = block, 0 = allow.
//
// WHY: the contract already says "the recommended option goes FIRST and its LABEL is
// prefixed `(Recommended)`" (CLAUDE.md DECISIONS), and the agent still shipped the marker
// in the option DESCRIPTION — where the UI never renders it, so the recommendation is
// invisible. A re-violated written rule is the textbook case for ENFORCEMENT, not a louder
// note ("enforcement is hooks, not judgment"). This closes the path so a non-compliant
// questionnaire can't be sent, rather than merely discouraging it.
//
// HOOKABILITY (verified KIT-T086, the way KIT-T014 verified `Task`): `AskUserQuestion` is a
// real harness tool name (a valid PreToolUse matcher — confirmed against live transcripts),
// and the PreToolUse payload carries `tool_input.questions[]`, each question an `options[]`
// of `{ label, description }`. PreToolUse blocks on exit 2 (hooks docs), feeding stderr back.
//
// BLOCKS a questionnaire if, for ANY question:
//   (a) NO option's label starts with `(Recommended)`  — no recommendation at all; and the
//       message escalates when the word appears in a DESCRIPTION instead (the lived bug).
//   (b) single-select: the `(Recommended)` option is not the FIRST option.
//   multiSelect relaxes (b) only — every recommended option is marked on its LABEL, but they
//   need not be first (the contract: "prepend it to each recommended option"); (a) still holds.
//
// This is an AGENT-DISCIPLINE rule, not a store rule — it fires regardless of `.ai/` adoption
// (a bad questionnaire is wrong in any repo). But it still FAILS OPEN on any error: a broken
// gate must never wedge the tool call (HOOK CONTRACT).

import { payload } from './lib.mjs';
import { triageFooter } from './lib/block-triage.mjs';
import { RECOMMENDED_MARKER } from './lib/question-checks.mjs';
import { checkFault } from './lib/check-fault.mjs';

const TOOLS = new Set(['AskUserQuestion', 'request_user_input']);
const MARKER = RECOMMENDED_MARKER;
let activeTool = 'AskUserQuestion';
let markerAtEnd = false;
const rule = () =>
  `recommended option FIRST; its LABEL must ${markerAtEnd ? 'end' : 'start'} with \`${MARKER}\`, not the description`;
// Matches the marker word in a description even when spelled/cased loosely, so the
// "marker in the wrong field" diagnosis catches the real miss (e.g. "recommended:" prose).
const DESC_MENTION = /\brecommended\b/i;

const label = (opt) => String((opt && opt.label) || '').trim();
const hasMarker = (opt) => {
  const value = label(opt).toLowerCase();
  const marker = MARKER.toLowerCase();
  return markerAtEnd ? value.endsWith(marker) : value.startsWith(marker);
};

try {
  const p = await payload();
  // Defensive: the matcher already scopes us, but never act on another tool if mis-wired.
  if (p.tool_name && !TOOLS.has(p.tool_name)) process.exit(0);
  activeTool = p.tool_name || activeTool;
  markerAtEnd = activeTool === 'request_user_input';

  const questions = (p.tool_input && p.tool_input.questions) || [];
  if (!Array.isArray(questions) || questions.length === 0) process.exit(0); // nothing to judge → allow

  const problems = [];
  for (let i = 0; i < questions.length; i++) {
    const q = questions[i] || {};
    const options = Array.isArray(q.options) ? q.options : [];
    if (options.length === 0) continue; // malformed/empty question — fail open on this one

    const name = q.header || q.question || `question #${i + 1}`;
    const recIndexes = options.map((o, idx) => (hasMarker(o) ? idx : -1)).filter((idx) => idx !== -1);

    // (a) no recommendation on any LABEL — the marker is absent or hiding in a description.
    if (recIndexes.length === 0) {
      const inDescription = options.some((o) => DESC_MENTION.test(String((o && o.description) || '')));
      problems.push(...(inDescription ? markerInDescriptionMsg(name) : noRecommendationMsg(name)));
    } else if (!q.multiSelect && recIndexes[0] !== 0) {
      // (b) the recommended option must be FIRST — single-select only. multiSelect may carry
      // several recommended options anywhere (the contract marks each LABEL, not their order).
      problems.push(...recNotFirstMsg(name, options[0]));
    }
  }

  if (problems.length) {
    process.stderr.write([
      '', `BLOCKED: non-compliant ${activeTool} (KIT-T086).`, `  Rule: ${rule()}.`, '',
      ...problems, ...example(), 'Every requirement of a questionnaire, before you resend: q gates question', triageFooter(),
    ].join('\n'));
    process.exit(2);
  }
  process.exit(0); // every question compliant
} catch (e) {
  checkFault('question-gate', 'recommended-placement', e);
  process.exit(0);
}

function markerInDescriptionMsg(name) {
  return [
    `"${name}": the word "Recommended" appears in an option DESCRIPTION, but no option LABEL ${markerAtEnd ? 'ends' : 'starts'} with`,
    `"${MARKER}" — so the marker renders nowhere and the recommendation is invisible. Move it to`,
    'the LABEL of the option you recommend, and put that option FIRST.',
    '',
  ];
}

function noRecommendationMsg(name) {
  return [
    `"${name}": No option carries a recommendation. EVERY question needs one: ${markerAtEnd ? 'suffix' : 'prefix'} the recommended`,
    `option's LABEL with "${MARKER}" and list it FIRST.`,
    '',
  ];
}

function recNotFirstMsg(name, firstOpt) {
  return [
    `"${name}": An option is marked "${MARKER}" but it is not FIRST (first is "${label(firstOpt)}").`,
    'Reorder so the recommended option leads.',
    '',
  ];
}

function example() {
  const recommendedLabel = markerAtEnd ? `Do X ${MARKER}` : `${MARKER} Do X`;
  return [
    '',
    '  options: [',
    `    { label: "${recommendedLabel}", description: "why X is the recommendation" },  // FIRST`,
    '    { label: "Do Y",                 description: "the alternative" },',
    '  ]',
    '',
    'For multiSelect, prepend the marker to EACH recommended option\'s label (order relaxed).',
    '',
  ];
}
