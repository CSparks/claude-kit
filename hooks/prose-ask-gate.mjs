#!/usr/bin/env node
// Stop — a request to the maintainer, or "work waits on you", written in prose instead of an AskUserQuestion
// (KIT-T1130, KIT-T1136, KIT-T1151, GG-D088). "If you need something, that needs to be a questionnaire or it's a
// process failure." The closing reply of the main thread is read; when it asks him for approval, a decision or an
// action, or says it waits on him ("waiting on you", "your call", "up to you", "let me know"), and the turn made no
// questionnaire call that reached him, the stop is blocked ONCE per distinct sentence with the instruction to ask it
// properly, and a process-failure ticket is filed in the kit store (one open ticket per session).
//
// A hard phrase in any message written since the last Stop run counts, not only the closing one (KIT-T1332); soft
// asks count in the closing reply only. A message an earlier Stop already read is not read again.
// Exempt: a subagent's report (its requests go to the orchestrator, which relays them as a questionnaire), a turn
// with a questionnaire that reached him, and, for the soft asks only ("want me to", "let me know"), a turn whose
// maintainer message was itself a question (open discussion). A hard phrase ("waiting on you", "your call", "up to
// you", "which one is it") blocks there too (GG-D093). Quoted text, code and past-tense descriptions never count
// (lib/prose-ask.mjs). A closing question that opens with "Which" or offers named options (A/B/C, numbered, a stated
// pick) is a hard ask (KIT-T1235), except while the brainstorming skill is active (the newest Skill call, lib/active-skill.mjs)
// and the question asks his view with no pick, no lettered or numbered options and no wait phrase: that is discussion and
// stands (KIT-T1733). Outside an adopted repo the gate runs against the unbounded store (KIT-T189).
// `stop_hook_active` allows; fails open on any error.
// Check-id: prose-ask (path glob matched against the project root, `.`). In a reply, a line under
// `// claude-kit-ignore-line prose-ask` (or a start/end block) is not read.

import { basename } from 'node:path';
import { fileProcessFailure } from '../scripts/kit-bug.mjs';
import { firstSighting } from './block-once.mjs';
import { adopted, excludeFooter, gitRoot, markerExcludedLines, pathExcluded, payload, unboundedRoot } from './lib.mjs';
import { brainstormingActive } from './lib/active-skill.mjs';
import { proseAskMatches } from './lib/prose-ask.mjs';
import { askOrQuiet } from './lib/quiet-advice.mjs';
import { CONCRETE_LEAD, rewordingFor, rewriteSentence } from './lib/prose-ask-rewording.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { turnCalls, turnText } from './lib/turn-text.mjs';
import { checkFault } from './lib/check-fault.mjs';

const CHECK_ID = 'prose-ask';
const QUESTION_TOOLS = new Set(['AskUserQuestion', 'request_user_input']);
const SENTENCE_SHOWN_CHARS = 240;

const closingText = (p, turn) => (typeof p.last_assistant_message === 'string' && p.last_assistant_message.trim()
  ? p.last_assistant_message
  : [...(turn?.blocks || [])].reverse().find((b) => b.kind === 'text')?.text || '');

// The asks the gate acts on: the closing reply (hard and soft asks) first, then the earlier messages no Stop gate has
// read yet (hard asks only: mid-turn commentary may phrase a soft question rhetorically). While the brainstorming skill
// is active, a discussable option question (his view asked, no pick, no lettered or numbered options, no wait) stands.
function turnAsks(p, turn, discussion, brainstorming) {
  const asks = (text) => proseAskMatches(unmarked(text)).filter((m) => !(brainstorming && m.discussable));
  const closing = asks(closingText(p, turn)).filter((m) => m.hard || !discussion);
  const earlier = (turn?.blocks || []).filter((b) => b.afterStop && b.kind === 'text').flatMap((b) => asks(b.text).filter((m) => m.hard));
  return [...closing, ...earlier];
}

function unmarked(text) {
  const { wholeFile, lines } = markerExcludedLines(text, CHECK_ID);
  if (wholeFile) return '';
  return text.split('\n').filter((_, i) => !lines.has(i + 1)).join('\n');
}

const message = ({ sentence, phrase }, root) => [
  '',
  `Prose request to the maintainer (KIT-T1130, KIT-T1136, KIT-T1151, GG-D088): your closing reply says "${phrase}" outside a questionnaire:`,
  `  "${sentence.slice(0, SENTENCE_SHOWN_CHARS)}"`,
  ...askOrQuiet(root, DAY_LINES),
  ...describingLines(phrase, sentence),
].join('\n');

const DAY_LINES = [
  'His rule: "If you need something, that needs to be a questionnaire or it\'s a process failure." Send the AskUserQuestion THIS turn:',
  'a plain summary first, the recommended option first with (Recommended) prepended to its label (q gates question). No prose version of',
  'it, no rewording that keeps the ask. A choice you can make and reverse yourself: make it and report it, never park it in a trailing',
  'line. An action only he can perform is an option too. A brainstorming skill\'s "end with the question" never overrides this: clarifying',
  'questions that are a wait go in the AskUserQuestion too (KIT-T1230). A hedged hand-back ("if you meant X, tell me", "I can do Y if you',
  'want") is the same ask (KIT-T1229). A closing question that offers named options, states a pick, or opens "Which ...?", is the same ask: the',
  'options go in the AskUserQuestion, brainstorming skill wording included (KIT-T1235); only an open question asking his view, with no pick,',
  'no lettered or numbered options and no wait, stands while that skill is active (KIT-T1733). A rollup heading ("Waiting on you:", "Needs your decision:",',
  '"Open for you:", "Decisions for you:") with list items under it is the same ask: each item is a ready decision, so send ONE AskUserQuestion',
  '(one question per decision, summary first, recommended option first) and keep the rollup to what happened (KIT-T1312).',
  'The fix: make the call and report it, or send AskUserQuestion.',
];

// When nothing waits on him and the sentence only describes (what an agent will report, what runs next), the wording that
// passes names who acts instead of addressing him (KIT-T1883); a hand-back phrase also gets the sentence itself reworded (KIT-T2020).
function describingLines(phrase, sentence) {
  const { kind, example } = rewordingFor(phrase);
  const swapped = rewriteSentence(sentence, phrase);
  return [
    `If nothing waits on him and the sentence only describes ${kind}, name who acts and say it without addressing him, for example:`,
    `  "${example}"`,
    ...(swapped ? [CONCRETE_LEAD, `  "${swapped.slice(0, SENTENCE_SHOWN_CHARS)}"`] : []),
  ];
}

const filing = (root, sessionId, { sentence, phrase }) => {
  const project = basename(root);
  return fileProcessFailure({
    gate: CHECK_ID,
    sessionId,
    title: `PROCESS FAILURE (${project} main thread): a reply said work waits on the maintainer ("${phrase}") with no questionnaire`,
    detail: `Stop gate prose-ask (KIT-T1151, GG-D088) blocked: ${sentence.slice(0, SENTENCE_SHOWN_CHARS)}`,
    project,
  });
};

try {
  const p = await payload();
  if (p.stop_hook_active || subagentId(p)) process.exit(0);
  const repoRoot = gitRoot();
  const root = adopted(repoRoot) ? repoRoot : unboundedRoot();
  if (!root || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const turn = p.transcript_path ? turnText(p.transcript_path) : null;
  const discussion = /\?$/.test(turn?.lastUser || '');
  const brainstorming = Boolean(p.transcript_path) && brainstormingActive(p.transcript_path);
  const [match] = turnAsks(p, turn, discussion, brainstorming);
  if (!match) process.exit(0);
  if (p.transcript_path && turnCalls(p.transcript_path, QUESTION_TOOLS).some((c) => !c.denied)) process.exit(0);
  const sessionId = p.session_id || 'nosession';
  if (!firstSighting(`prose-ask-${sessionId}`, match.sentence)) process.exit(0);
  const filed = filing(root, sessionId, match);
  process.stderr.write(`${message(match, root)}\n${filed.note}\n${excludeFooter(CHECK_ID)}`);
  process.exit(2);
} catch (e) {
  checkFault('prose-ask-gate', CHECK_ID, e);
}
process.exit(0);
