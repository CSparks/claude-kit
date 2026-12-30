// closing-reply — what is wrong with the closing reply of a turn (KIT-T1888, RDG-D275, KIT-D189). Two kinds:
//   problems  refuse the reply once: sectioned with headings, or a first line that does not answer the question he last asked
//   overages  only nudge toward concision, never refuse: over the word or line ceiling, a bullet rollup (too many bullets or a
//             long one). A reply with more to say than fits is allowed.
// Fenced code is not counted. A reply he asked to expand, or a turn he opened with a slash command (/standup, /prime), is
// exempt (expandAsked).
//   closingProblems(reply, question) -> [string] one plain problem each
//   lengthOverages(reply, limits)    -> [string] one plain overage each; a limit of Infinity is never over
//   shortening(question)             -> lines telling the writer how to fix a refused reply
//   concisionNudge(overages, limits) -> lines suggesting concision for a reply over a ceiling
//   shapeHint(limits)         -> the one line that states the shape before the reply is written (KIT-T1944), and the dry run
//                                of every Stop check to run on the draft (KIT-T2020)
//   The caller passes as `question` his latest message (lib/latest-message.mjs) only while no closing reply has answered it.

import { isAnswersLine } from './asked-notice.mjs';

const FENCE = /```[\s\S]*?(?:```|$)/g;
const HEADING = /^\s*#{1,6}\s+\S|^\s*\*\*[^*\n]{2,80}\*\*:?\s*$/m;
const BULLET = /^\s*(?:[-*•]|\d+[.)])\s+/;
const EXPAND = /\b(?:expand|elaborate|more details?|in detail|in full|full (?:list|report|details?|version|story)|walk me through|longer version|explain (?:fully|everything)|rollup|standup|list (?:all|every(?:thing)?)|report on)\b/i;
const COMMAND_TURN = /<command-name>\s*\/?[\w:-]+\s*<\/command-name>|^\s*\/[a-z][\w:-]*(?:\s|$)/i;
const ANSWER_LEAD = /^(?:yes|yep|yeah|no|nope|not|none|nothing|neither|both|done|fixed|because|correct|right|wrong|true|false|never|always|partly|partially|mostly|almost|nearly|maybe|probably|honestly|unclear|unknown|i (?:don'?t|do not) know|you'?re right|you are right|there (?:is|was|are|were)|one|\d)\b/i;
const STOPWORDS = new Set('that this with from what when where which while have does into your there their about would could should them they then than were been being just like also only some more most very much many such here what\'s it\'s why how who whom whose'.split(' '));
const STEM = 4;
const SHOWN_QUESTION_CHARS = 140;

const own = (text) => String(text || '').replace(FENCE, ' ');
const wordsOf = (text) => text.split(/\s+/).filter(Boolean);
const stems = (text) => new Set(wordsOf(text.toLowerCase().replace(/[^a-z0-9\s']/g, ' ')).filter((w) => w.length >= STEM && !STOPWORDS.has(w)).map((w) => w.slice(0, STEM)));

export const expandAsked = (lastUser) => EXPAND.test(String(lastUser || '')) || COMMAND_TURN.test(String(lastUser || ''));

const asked = (lastUser) => /\?/.test(String(lastUser || ''));
const plainLine = (line) => line.replace(/^[\s#>*_\-•]+|[*_`]/g, '').trim();

// The asked hook orders its answers line first, so the answer to the question in hand is the line under that one.
function answersFirst(reply, lastUser) {
  const lines = own(reply).split('\n').filter((l) => plainLine(l));
  const announced = lines.length > 0 && isAnswersLine(lines[0]);
  const first = plainLine(lines[announced ? 1 : 0] || '');
  if (!first) return !announced;
  if (ANSWER_LEAD.test(first)) return true;
  const question = stems(String(lastUser));
  return [...stems(first)].some((s) => question.has(s));
}

export function closingProblems(reply, lastUser) {
  const problems = [];
  if (HEADING.test(own(reply))) problems.push('sectioned with headings');
  if (asked(lastUser) && !answersFirst(reply, lastUser)) problems.push('the first line does not answer his question');
  return problems;
}

export function lengthOverages(reply, limits) {
  const text = own(reply);
  const lines = text.split('\n').filter((l) => l.trim());
  const bullets = lines.filter((l) => BULLET.test(l));
  const words = wordsOf(text).length;
  const overages = [];
  if (words > limits.words) overages.push(`${words} words, over the soft ceiling of ${limits.words}`);
  if (lines.length > limits.lines) overages.push(`${lines.length} lines, over the soft ceiling of ${limits.lines}`);
  if (bullets.length > limits.bullets) overages.push(`a rollup of ${bullets.length} bullets, over ${limits.bullets}`);
  const long = bullets.filter((b) => wordsOf(b).length > limits.bulletWords).length;
  if (long) overages.push(`${long} bullet${long === 1 ? '' : 's'} over ${limits.bulletWords} words`);
  return overages;
}

export function shortening(lastUser) {
  const question = String(lastUser || '').replace(/\s+/g, ' ').trim().slice(0, SHOWN_QUESTION_CHARS);
  return [
    `Rewrite it: ${asked(lastUser) ? `the first line answers "${question}" in plain words` : 'the first line says what changed or what happens next'}; no headings;`,
    'commit lists, ticket words and rollups go to the ticket or a file, not here. A reply he asked to expand is exempt.',
  ];
}

export function shapeHint({ lines }) {
  return `Closing reply shape (KIT-T1888, KIT-D189): the first line answers what he last asked; no headings, and a bold label on its own line, "**What changed:**", is one, and so is one that opens a list, "**Where each one stands:**" over its bullets: open the list with a plain sentence, "Where each one stands:", in a relayed report of an agent too; about ${lines} lines, longer only when the content needs it; commit lists, ticket words and rollups go to the ticket or a file. Dry-run the draft before sending: q gates reply --draft <file> runs every Stop check (KIT-T2020); a sentence about an agent or session must name who acts and never address him, not "That session will tell me when the agent stops" but "the session reports when its agent stops". An assumption never ends with an invitation to correct it, never "If you meant a different repo, say which one.": state the choice and where it is recorded, write "Took it as the game repo; recorded in its ticket." (a real question goes by AskUserQuestion).`;
}

export function concisionNudge(overages, { lines, words, bullets, bulletWords }) {
  const ceilings = [Number.isFinite(lines) && `${lines} lines`, Number.isFinite(words) && `${words} words`, Number.isFinite(bullets) && `${bullets} bullets of at most ${bulletWords} words`].filter(Boolean);
  return [
    `Concision nudge (KIT-D189, soft, not a block): ${overages.join('; ')}.`,
    `The default is a short reply: the answer first, ${ceilings.join(', ')}, other news in one line. Keep what the reader needs even when it runs over; trim only what he does not.`,
  ];
}
