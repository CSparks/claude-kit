// asked-detect — the questions in a message the maintainer wrote (KIT-T1821). A question is a sentence that ends in "?", a
// "why/how/what ..." sentence with a verb after the question word and no "?", or an "I don't know why ..." / "I wonder how ..."
// statement of not knowing. A polite request ("Can you push it?") is no question; "Can you explain why ...?" is.
//
//   questionsIn(text) -> [sentence]   each question sentence as written, oldest first, at most MAX_QUESTIONS
//
// Fenced code, quoted text, inline code and blockquotes are never the writer's own question (lib/prose-ask.mjs ownVoice).

import { ownVoice } from '../../lib/prose-ask.mjs';

export const MAX_QUESTIONS = 6;
const MIN_CHARS = 3;
const MAX_CHARS = 600;
const SENTENCE_BREAK = /(?<=[.!?])\s+|\n+/;
const FENCE = /```[\s\S]*?(?:```|$)/g;
const BLOCKQUOTE = /^[ \t]*>.*$/gm;

const REQUEST_OPENER = /^(?:can|could|would|will)\s+you\b/i;
const ASKS_TO_KNOW = /\b(?:tell|explain|say|confirm|why|how|what|which|whether|if|where|when|who)\b/i;
const WH_START = /^(?:why|how|what|when|where|who|whom|whose|which)\b/i;
const WH_VERB = /^(?:why|how|what|when|where|who|whom|whose|which)\s+(?:\w+\s+){0,3}?(?:is|are|was|were|do|does|did|can|could|should|would|will|has|have|had|isn't|aren't|wasn't|doesn't|didn't|won't|can't|couldn't|shouldn't|wouldn't|hasn't|haven't)\b/i;
const WH_STATEMENT = /^(?:what|how|why)\s+(?:i|we)\s+(?:mean|meant|changed|did|do|want|need|think|found|said)\b/i;
const NOT_KNOWING = /\b(?:i\s+(?:don'?t|do not|didn'?t|can'?t|cannot|couldn'?t)\s+(?:know|understand|get|see|remember)|i(?:'m| am)\s+(?:not sure|unsure|confused|wondering)|i\s+wonder|(?:have\s+)?no idea|not sure|unclear)\b[^.?!\n]{0,60}?\b(?:why|how|what|where|when|who|which|if|whether)\b/i;
const IMPERATIVE_ASK = /^(?:tell me|explain|show me)\b[^.?!\n]*\b(?:why|how|what|which|whether|if)\b/i;

function isQuestion(sentence) {
  const text = ownVoice(sentence).replace(/\s+/g, ' ').trim();
  if (text.length < MIN_CHARS) return false;
  if (text.endsWith('?')) return !(REQUEST_OPENER.test(text) && !ASKS_TO_KNOW.test(text.replace(REQUEST_OPENER, '')));
  if (NOT_KNOWING.test(text) || IMPERATIVE_ASK.test(text)) return true;
  return WH_START.test(text) && WH_VERB.test(text) && !WH_STATEMENT.test(text) && !text.endsWith('!');
}

export function questionsIn(text) {
  if (typeof text !== 'string' || !text.trim()) return [];
  const body = text.replace(FENCE, ' ').replace(BLOCKQUOTE, ' ');
  return body.split(SENTENCE_BREAK).map((s) => s.replace(/\s+/g, ' ').trim()).filter(Boolean).filter(isQuestion).slice(0, MAX_QUESTIONS).map((s) => s.slice(0, MAX_CHARS));
}
