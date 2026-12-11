// closing-reply — what makes the closing reply of a turn too long or off the question (KIT-T1888, RDG-D275): over the word
// or line ceiling, sectioned with headings, a bullet rollup (too many bullets or a long one), or a first line that does not
// answer the question he last asked. Fenced code is not counted. A reply he asked to expand, or a turn he opened with a slash
// command (/standup, /prime), is exempt (expandAsked).
//   closingProblems(reply, question, limits) -> [string] one plain problem each;  shortening(problems, question, limits) -> lines
//   The caller passes as `question` his latest message (lib/latest-message.mjs) only while no closing reply has answered it.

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

function answersFirst(reply, lastUser) {
  const first = plainLine(own(reply).split('\n').find((l) => plainLine(l)) || '');
  if (!first || ANSWER_LEAD.test(first)) return true;
  const question = stems(String(lastUser));
  return [...stems(first)].some((s) => question.has(s));
}

export function closingProblems(reply, lastUser, limits) {
  const text = own(reply);
  const lines = text.split('\n').filter((l) => l.trim());
  const bullets = lines.filter((l) => BULLET.test(l));
  const words = wordsOf(text).length;
  const problems = [];
  if (words > limits.words) problems.push(`${words} words, over the ceiling of ${limits.words}`);
  if (lines.length > limits.lines) problems.push(`${lines.length} lines, over the ceiling of ${limits.lines}`);
  if (HEADING.test(text)) problems.push('sectioned with headings');
  if (bullets.length > limits.bullets) problems.push(`a rollup of ${bullets.length} bullets, over ${limits.bullets}`);
  const long = bullets.filter((b) => wordsOf(b).length > limits.bulletWords).length;
  if (long) problems.push(`${long} bullet${long === 1 ? '' : 's'} over ${limits.bulletWords} words`);
  if (asked(lastUser) && !answersFirst(reply, lastUser)) problems.push('the first line does not answer his question');
  return problems;
}

const ceilingClause = ({ lines, words }) => {
  const parts = [Number.isFinite(lines) && `${lines} lines`, Number.isFinite(words) && `${words} words`].filter(Boolean);
  return parts.length ? `at most ${parts.join(' and ')} in all: ` : '';
};

export function shortening(problems, lastUser, limits) {
  const question = String(lastUser || '').replace(/\s+/g, ' ').trim().slice(0, SHOWN_QUESTION_CHARS);
  return [
    `Rewrite it: ${asked(lastUser) ? `the first line answers "${question}" in plain words` : 'the first line says what changed or what happens next'};`,
    `then ${ceilingClause(limits)}no headings, at most ${limits.bullets} short bullets each at most ${limits.bulletWords} words, other news in one line;`,
    'commit lists, ticket words and rollups go to the ticket or a file, not here. A reply he asked to expand is exempt.',
  ];
}
