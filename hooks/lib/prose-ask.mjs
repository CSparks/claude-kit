// prose-ask — the sentences of a reply that ask the maintainer for approval, a decision or an action, or say that
// work waits on him, in prose, including a hedged hand-back ("if you meant X, tell me", "I can do Y if you want")
// (KIT-T1130, KIT-T1136, KIT-T1151, KIT-T1229, GG-D088). A request to him goes in an
// AskUserQuestion; the prose-ask-gate Stop hook uses this. A closing question that opens with "Which" or offers named
// options is a hard ask too (lib/option-question.mjs, KIT-T1235).
//
//   proseAskMatches(text) -> [{ sentence, phrase, hard }] the matched sentences, oldest first, with the phrase that matched;
//                            the closing option question also carries `discussable`: it asks his view, and the reply holds
//                            no pick, no lettered or numbered options and no wait phrase (KIT-T1733)
//   proseAsks(text)       -> the matched sentences only ([] when none)
//   hasHardAsk(text)      -> true when a sentence says work waits on him (waiting on you, your call, a "Your calls" lead-in,
//                            yours to decide, pending your decision, up to you, which one is it ...)
//
// Text that is not the reply's own voice never counts: fenced and inline code, blockquote lines, and text inside
// double quotes (the maintainer's words, a message quoted back). A sentence in the past tense, or one that negates the
// ask ("he didn't want me to"), describes and needs nothing from him. So does a wait phrase a negation governs in its
// own clause ("Nothing else needs your input", KIT-T1273), and a notice relayed from the kit's machinery in the past tense
// when the next sentence says the work went on (KIT-T1811). A closing UAT receipt's open invitation to report what he sees
// is not an ask when the reply offers no options and asks nothing else (KIT-T1874).

import { optionQuestionMatch } from './option-question.mjs';

const OWNER = "(?:your|chris'?s?|his|the maintainer'?s)";

// Phrases that name a need of his; inside a relative clause ("anything that needs your decision") they describe, not ask.
const OWNER_CALL = new RegExp(`\\b${OWNER} call\\b`, 'i');
const RELATIVE_NEEDS = /\bneeds? (?:your|chris'?s?) (?:say|call|go|go-ahead|approval|decision|input|answer|ok|sign-?off)\b/i;
const RELATIVE_OWNED = /\b(?:your|chris'?s?) (?:approval|go-ahead|sign-?off)\b/i;
const RELATIVE_EXEMPT = new Set([OWNER_CALL, RELATIVE_NEEDS, RELATIVE_OWNED]);
const RELATIVE_LEAD = /(\w+)[\s,]+(?:that|which)\s+(?:\w+\s+){0,2}$/i;
const NOT_A_NOUN = new Set(['is', 'are', 'was', 'were', 'be', 'if', 'so', 'see', 'say', 'mean', 'means', 'like']);

function inRelativeClause(sentence, found) {
  const lead = RELATIVE_LEAD.exec(sentence.slice(0, found.index));
  return Boolean(lead) && !NOT_A_NOUN.has(lead[1].toLowerCase());
}

// "If it still says 18%, tell me and I'll check" reports back on a check he may run; it asks nothing of him.
const TELL_ME = /\btell me\b/i;
const CONDITIONAL_REPORT = /^if (?!you\b).*\bI'll\b/i;

// HARD phrases say work waits on him; they block even when his newest message was a question (GG-D093), and a
// reply carrying one lets the questionnaire gate pass a questionnaire.
const HARD_PHRASES = [
  /\b(?:waiting|awaiting) (?:on |for )?(?:you|your|chris)\b/i,
  OWNER_CALL,
  new RegExp(`^[\\s#>*_\\-•\\d.)]*${OWNER} calls?\\b\\s*(?:[:,—–-]|$)`, 'i'),
  /\byours to (?:decide|choose|pick|call|say|sign)\b/i,
  /\bpending (?:your|chris'?s?) (?:decisions?|calls?|input|approval|answer|go-ahead|sign-?off|say)\b/i,
  /\bup to (?:you|chris)\b/i,
  /\bfor (?:you|chris) to (?:decide|choose|pick|say|call|sign)\b/i,
  /\bopen for (?:you|chris)\b/i,
  /\bwhich (?:one )?is it\b/i,
];

// A hedged hand-back: "if you meant X, just say so", "I can do Y if you want" — the ask in a conditional.
function conditionalOffers() {
  const wish = "(?:meant|want|wish|prefer|would (?:like|rather|prefer)|'d (?:like|rather|prefer)|need)";
  const handBack = '(?:just |please |simply )?(?:say|reply|respond|ping|message|flag|shout|holler|send)\\b';
  // A bare "just say" asks him only as a request: at the head of a clause or after "you can", "please", "feel free to".
  // "the classes just respond" has a third-party subject and asks nothing.
  const requestLead = "(?:^|[,;:—–]\\s*|\\s-\\s|\\b(?:and|or|then|so|please|feel free to|you (?:can|could|may|might|should|'d))\\s+)";
  return [
    new RegExp(`\\bif you ${wish}\\b[^.?!\\n]*?[,;]?\\s*${handBack}`, 'i'),
    new RegExp(`${requestLead}(?:just|simply) ${handBack}`, 'i'),
    new RegExp(`\\bI (?:can|could|will|would|'ll)\\b[^.?!\\n]*\\bif you (?:want|wish|like|prefer|'d like)\\b`, 'i'),
    new RegExp(`\\bif you ${wish}\\b[^.?!\\n]*?,\\s*I (?:can|could|will|would|'ll)\\b`, 'i'),
  ];
}

const SOFT_PHRASES = [
  RELATIVE_NEEDS,
  /\bneed (?:\w+ )?from (?:you|chris)\b/i,
  RELATIVE_OWNED,
  /\b(?:want me to|do you want|should I|shall I|would you like me to)\b/i,
  /\blet me know\b/i,
  /\bonce you (?:sign|approve|say|confirm)\b/i,
  /\bsay the word\b/i,
  TELL_ME,
  /\bsay so if you (?:want|prefer|would like)\b/i,
  ...conditionalOffers(),
];

// A reply that says the next step waits on his answer ("before I scope it", "once you pick") is a wait, never a discussion.
const SCOPE_WAIT = /\b(?:before|until) I (?:scope|start|build|plan|write|draft|begin|dispatch|commit)\b|\bonce you (?:answer|reply|pick|choose|decide)\b/i;

const DESCRIPTIVE = [
  /\b(?:was|were|had been|been) (?:\w+ )?(?:waiting|awaiting)\b/i,
  /\bwaited (?:on|for)\b/i,
  /\b(?:didn'?t|did not|doesn'?t|does not|don'?t|do not|never|not) (?:\w+ )?(?:want|need) me to\b/i,
  /\b(?:you|chris|he|she|they|the maintainer) (?:said|told|asked|wrote|wanted|decided|waited|let)\b/i,
];

// A wait phrase is not an ask when a negation governs it in its own clause: a quantifier-negation anywhere before it
// ("Nothing else needs your input", "No decision needs your input", "Nothing is waiting on you") or a verb-negation
// right before it ("does not need your input", "no longer waiting on you").
const CLAUSE_BREAK = /[,;:—–]|\s-\s|\b(?:but|however|yet|although|though)\b/gi;
const QUANTIFIER_NEGATION = /\b(?:nothing|nobody|no one|none|neither|nor|no)\b/i;
const VERB_NEGATION = /(?:\b(?:not|never|no longer)|n't)\s+(?:\w+\s+){0,2}$/i;

// A wait phrase bordered by a pipe is one name in a "A | B | C" list of panels, columns or tabs of a design being described.
function pipeListed(sentence, found) {
  const before = sentence.slice(0, found.index);
  const after = sentence.slice(found.index + found[0].length);
  return /\|\s*$/.test(before) || /^\s*\|/.test(after);
}

// A capitalised "Waiting on you" used as a name: after "with", "the", "a" ... or before "panel", "column", "first" ...
// ("one stacked column with Waiting on you first"). A lowercase phrase, or one followed by "to decide", is a real wait.
// It is also a name when it sits next to a status name in a comma list ("To do, In progress, Waiting on you, Done").
const NAME_LEAD = /\b(?:with|the|a|an|under|above|below|into|plus|shows?|showing|called|named|labell?ed)\s+$/i;
const NAME_TRAIL = /^\s+(?:panel|column|tab|section|first|last|count|badge|list|card|group|header|heading|row|bucket|lane|pane)s?\b/i;
const STATUS_NAME = '(?:To ?do|In progress|In review|Doing|Done|Review|Backlog|Blocked|Up next|Ready|Open|Closed|Inbox|Questions|Mentions)';
const LIST_JOIN = ',\\s*(?:(?:and|or)\\s+)?';
const STATUS_BEFORE = new RegExp(`\\b${STATUS_NAME}${LIST_JOIN}$`);
const STATUS_AFTER = new RegExp(`^${LIST_JOIN}${STATUS_NAME}\\b`);
// The name as the subject of a sentence about the element ("Waiting on you is large and first"), or set off as a label in bold,
// underscores or single quotes ("the **Waiting on you** panel"). A heading's colon inside the bold ("**Waiting on you:**") is no label.
const NAME_SUBJECT = /^\s+(?:is|are|was|were|stays|remains|comes|sits|shows|reads|has|gets|looks|appears)\b/;
const LABEL_END = '(?=$|\\s+[a-z]|[).,;])';
const LABEL_WRAPS = [[/[*_]+$/, new RegExp(`^[*_]+${LABEL_END}`)], [/['‘]$/, new RegExp(`^['’]${LABEL_END}`)]];
const wrappedLabel = (before, after) => LABEL_WRAPS.some(([open, close]) => open.test(before) && close.test(after));

function panelNamed(sentence, found) {
  const before = sentence.slice(0, found.index);
  const after = sentence.slice(found.index + found[0].length);
  if (/^(?:waiting|awaiting)\b/i.test(found[0]) && wrappedLabel(before, after)) return true;
  if (!/^(?:W|Aw)(?:aiting)\b/.test(found[0])) return false;
  if (/^\s+to\b/i.test(after)) return false;
  return NAME_LEAD.test(before) || STATUS_BEFORE.test(before) || STATUS_AFTER.test(after) || NAME_TRAIL.test(after) || NAME_SUBJECT.test(after);
}

function negatedBefore(sentence, index) {
  const breaks = [...sentence.slice(0, index).matchAll(CLAUSE_BREAK)];
  const last = breaks[breaks.length - 1];
  const clauseStart = last ? last.index + last[0].length : 0;
  const prefix = sentence.slice(clauseStart, index);
  return QUANTIFIER_NEGATION.test(prefix) || VERB_NEGATION.test(prefix);
}

const FENCE =/```[\s\S]*?(?:```|$)/g;
const INLINE_CODE = /`[^`\n]*`/g;
const BLOCKQUOTE = /^[ \t]*>.*$/gm;
const QUOTED = /"[^"\n]*"|“[^”\n]*”/g;
const SENTENCE_BREAK = /(?<=[.!?])\s+|\n+/;

export const ownVoice = (text) => text.replace(FENCE, ' ').replace(BLOCKQUOTE, ' ').replace(INLINE_CODE, ' ').replace(QUOTED, ' ').replace(/\.{2,}/g, '…');
// A sentence that still says work is parked or stopped is never a description of the past.
const STILL_WAITING = /\b(?:is|are|am|remains?|stays?) (?:\w+ )?(?:paused|waiting|stopped|halted|blocked|on hold|held)\b|\bnothing (?:runs|ships|moves|happens|starts)\b|\buntil (?:then|you)\b|\bstill (?:waiting|needs?|pending)\b/i;
const descriptive = (sentence) => !STILL_WAITING.test(sentence) && DESCRIPTIVE.some((re) => re.test(sentence));

// A relayed notice: the kit's own machinery (kit, hook, gate ...) asked for something in the past tense, and the next sentence
// says the work went on ("The kit asked me to wait for your sign-off. ... so I had the same writer continue."). Only that
// sentence is exempt; a person as subject, a present tense, a second clause or a question after it keeps the block.
const MACHINERY_ASKED = /^(?:the |a |this |that )?(?:[a-z-]+ )?(?:kit|hook|gate|harness|broker|checker|linter)\s+(?:asked|wanted|required|said|told|needed|demanded|insisted|expected)\b/i;
const WORK_WENT_ON = /\b(?:I|we) (?:had (?!to\b)|let |kept |went |carried |continued|proceeded|resumed|ran |dispatched|started|finished|made |took |applied|committed|built|wrote)/i;
const PARKED = /;|[—–]|\b(?:until|unless|still|pending|paused|halted|stopped|held|blocked|wait|waiting|tell me|let me know)\b/i;

function relayedNotice(sentence, next) {
  if (!MACHINERY_ASKED.test(sentence) || PARKED.test(sentence.replace(/\bto wait\b/i, ''))) return false;
  return Boolean(next) && WORK_WENT_ON.test(next) && !PARKED.test(next);
}

// A rollup heading that names what waits on him ("Waiting on you:", "**Needs your decision:**", "Decisions for you") with at
// least one list item under it is the same ask as the sentence: each item is a decision to put in a questionnaire (KIT-T1312).
const HEADING_WORDS = [
  'waiting (?:on|for) (?:you|chris)', 'awaiting (?:your \\w+|you)', 'needs? (?:your|chris\'?s?) \\w+(?:[- ]\\w+)?', 'needs? (?:a )?(?:decision|input|answer)s? from (?:you|chris)',
  'open for (?:you|chris)', 'decisions?(?: needed)?(?: for| from) (?:you|chris)', 'questions? for (?:you|chris)', 'for (?:you|chris) to (?:decide|choose|pick|say|sign)',
  '(?:your|chris\'?s?) (?:decisions?|call|calls|input|approval)', 'actions? (?:needed )?from (?:you|chris)', 'blocked on (?:you|chris)', 'pending (?:your|chris\'?s?) \\w+',
].join('|');
const HEADING = new RegExp(`^(?:#{1,6}\\s*)?(?:[*_]{1,2}\\s*)?(?:${HEADING_WORDS})\\s*:?\\s*(?:[*_]{1,2})?\\s*:?\\s*$`, 'i');
const LIST_ITEM = /^\s*(?:[-*•]|\d+[.)])\s+\S/;

function headingAsks(own) {
  const lines = own.split('\n');
  return lines.flatMap((line, i) => {
    const heading = HEADING.exec(line.trim());
    if (!heading || descriptive(line)) return [];
    const item = lines.slice(i + 1).find((l) => l.trim());
    if (!item || !LIST_ITEM.test(item)) return [];
    const phrase = line.trim().replace(/^#+\s*|[*_:]/g, '').trim();
    return [{ sentence: `${phrase}: ${item.replace(/^\s*(?:[-*•]|\d+[.)])\s+/, '').replace(/\s+/g, ' ').trim()}`, phrase, hard: true }];
  });
}

// A closing UAT receipt may end with an open invitation to report what he sees (KIT-T1874, approved by the maintainer):
// "tell me what looks wrong", in the reply's last paragraph, which names what he runs and what he does in it, in a reply
// that offers no options and no pick and asks nothing else. Any other ask, a closing option question or an offered option
// still blocks the whole reply.
const INVITATION = /\b(?:tell me|let me know)\s+(?:what|how|where|whether|if|anything)\b/i;
const RUNS = /`[^`\n]+`|\b(?:run|launch|start|open|load)\b/i;
const DOES = /\b(?:walk|climb|click|press|drive|fly|enter|look|watch|try|drag|scroll|play|type|select|zoom|turn|move|go|hold|tap|steer|place)\b/i;
const OPTIONS_OFFERED = /^\s*(?:[-*•]\s*)?(?:\(?[A-H][).:]\s|[*_]*option\s+[A-H1-9]\b)|\b(?:I'?d (?:pick|go with|choose)|my (?:pick|recommendation)|I recommend|\(recommended\))/im;
const PARAGRAPHS = /\n\s*\n/;
const squash = (s) => s.replace(/\s+/g, ' ').trim();
const lastParagraph = (text) => text.split(PARAGRAPHS).map((p) => p.trim()).filter(Boolean).pop() || '';

function uatInvitationOnly(text, own, asks, closing) {
  if (closing || !asks.length || OPTIONS_OFFERED.test(own)) return false;
  const closingOwn = squash(lastParagraph(own));
  const receipt = lastParagraph(text);
  return RUNS.test(receipt) && DOES.test(receipt)
    && asks.every((m) => !m.hard && INVITATION.test(m.sentence) && closingOwn.includes(m.sentence));
}

export function proseAskMatches(text) {
  if (typeof text !== 'string' || !text) return [];
  const own = ownVoice(text);
  const segments = own.split(SENTENCE_BREAK).map((s) => s.replace(/\s+/g, ' ').trim()).filter(Boolean);
  const headings = headingAsks(own);
  const sentences = segments.flatMap((sentence, i) => {
    if (descriptive(sentence) || relayedNotice(sentence, segments[i + 1])) return [];
    const live = (re) => {
      const found = re.exec(sentence);
      if (found && RELATIVE_EXEMPT.has(re) && inRelativeClause(sentence, found)) return null;
      if (found && re === TELL_ME && CONDITIONAL_REPORT.test(sentence)) return null;
      return found && !negatedBefore(sentence, found.index) && !pipeListed(sentence, found) && !panelNamed(sentence, found) ? found : null;
    };
    const hard = HARD_PHRASES.map(live).find(Boolean);
    const hit = hard || SOFT_PHRASES.map(live).find(Boolean);
    return hit ? [{ sentence, phrase: hit[0], hard: Boolean(hard) }] : [];
  });
  const headed = (m) => headings.some((h) => m.sentence.replace(/^[^a-z]+/i, '').toLowerCase().startsWith(h.phrase.toLowerCase()));
  const asks = [...sentences.filter((m) => !headed(m)), ...headings];
  const closing = optionQuestionMatch(own, segments);
  if (uatInvitationOnly(text, own, asks, closing && !descriptive(closing.sentence) ? closing : null)) return [];
  if (!closing || descriptive(closing.sentence)) return asks;
  const rest = asks.filter((m) => m.sentence !== closing.sentence);
  const discussable = closing.discussable && !asks.some((m) => m.hard) && !SCOPE_WAIT.test(own);
  return [...rest, { ...closing, hard: true, discussable }];
}

export const hasHardAsk = (text) => proseAskMatches(text).some((m) => m.hard);

export const proseAsks = (text) => proseAskMatches(text).map((m) => m.sentence);
