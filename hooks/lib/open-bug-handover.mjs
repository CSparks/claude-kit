// open-bug-handover.mjs — does a closing reply hand the maintainer something to try while a bug is open (KIT-T1817, KIT-T1759)?
//
//   offersToTry(reply)            -> true when the reply asks him to try anything: a line led by "To try:", "To fly:", "To look at:" or
//                                    "UAT:", a "UAT:" step in a sentence, "to try X", or "you can try/open/run/click/drag"
//   noTestReason(reply)           -> the reason of a `[no-test: <reason>]` tag, '' when there is none or its reason is empty
//   handsNothingOver(reply)       -> a valid [no-test: <reason>] tag and no offer to try
//   namesBug(reply, bug)          -> the reply cites the bug's id, or says in plain words what its title says: two of the title's
//                                    distinct words (one, for a title with one), compared by stem (question-grounding.mjs)
//   offerSentences(reply)         -> each offer to try, as the sentence it opens
//   offersOnlyElsewhere(reply, landingText) -> every offer names the kit's own web UI and shares no word with the landing
//   stillBlocking(reply, bug, landedSubjects?) -> '' when the reply may pass for that open bug (also when every offer is the kit's own web UI,
//                                    unrelated to the landing); 'handover' when it offers something to try (a waiver or a fix is
//                                    needed); 'unmentioned' when it hands nothing over but never tells him the bug is open
//
// A reply that hands nothing over cannot give him a feature to run into a bug, so it needs no waiver, but it must still tell him the bug is open.

import { foldedStems } from './question-grounding.mjs';

export const UAT_LEADS = ['To fly', 'To try', 'To look at', 'UAT'];
// A line led by one of UAT_LEADS (bold, bulleted or quoted; an optional ", at <sha>" before the colon) and followed by text.
export const UAT_LINE = new RegExp(String.raw`(?:^|\n)[ \t>*-]*(?:${UAT_LEADS.join('|')})\b[^:\n]{0,60}:[*_\x60\s]*[^\s*_\x60]`, 'i');

const UAT_STEP = /\bUAT\s*:\s*\S/i;
const TO_TRY = /\b(?<!nothing |nothing else |no |not )to (?:try|fly|look at)\b/i;
const YOU_CAN = /\b(?:you|he) (?:can|could|should) (?:try|open|run|click|drag)\b/i;
const NO_TEST = /\[no-?test:\s*([^\]\n]*)\]/i;
const MIN_SHARED_WORDS = 2;

export const offersToTry = (reply) => [UAT_LINE, UAT_STEP, TO_TRY, YOU_CAN].some((re) => re.test(String(reply || '')));

export const noTestReason = (reply) => (NO_TEST.exec(String(reply || ''))?.[1] || '').trim();

export const handsNothingOver = (reply) => Boolean(noTestReason(reply)) && !offersToTry(reply);

const KIT_WEB_UI = /\bweb UI\b|(?:127\.0\.0\.1|localhost):\d{2,5}\b/i;
const OFFER_FORMS = [UAT_LINE, UAT_STEP, TO_TRY, YOU_CAN].map((re) => new RegExp(re.source, 'gi'));
const sentenceFrom = (text, at) => text.slice(at).trimStart().split(/(?<=[.!?])\s|\n/)[0];

/** Each offer to try in the reply, as the sentence it opens. */
export const offerSentences = (reply) => OFFER_FORMS.flatMap((re) => [...String(reply || '').matchAll(re)].map((m) => sentenceFrom(String(reply), m.index)));

// An offer that names the kit's own web UI and shares no word with the landing (its commit subjects, the files the bug names, the
// bug's title) is something else to try, not a hand-over of what landed.
export function offersOnlyElsewhere(reply, landingText) {
  const offers = offerSentences(reply);
  const landing = foldedStems(landingText);
  return offers.length > 0 && offers.every((o) => KIT_WEB_UI.test(o) && ![...foldedStems(o)].some((stem) => landing.has(stem)));
}

export function namesBug(reply, bug) {
  if (bug.id && new RegExp(String.raw`(?<![\w-])${bug.id}(?![\w-])`).test(String(reply || ''))) return true;
  const wanted = foldedStems(bug.title);
  if (!wanted.size) return false;
  const said = foldedStems(reply);
  return [...wanted].filter((stem) => said.has(stem)).length >= Math.min(MIN_SHARED_WORDS, wanted.size);
}

export function stillBlocking(reply, bug, landedSubjects = '') {
  const elsewhere = offersOnlyElsewhere(reply, `${landedSubjects} ${bug.title} ${(bug.matched || []).join(' ')}`);
  if (elsewhere) return '';
  if (!handsNothingOver(reply)) return 'handover';
  return namesBug(reply, bug) ? '' : 'unmentioned';
}
