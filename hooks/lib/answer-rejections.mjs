// answer-rejections — does a questionnaire answer reject its question, or say it could not be followed (KIT-T2519)? Such an
// answer rules on nothing, whatever instruction follows it. The words live in answer-rejections.json, shared with the Rust hook.
//
//   rejectionIn(answer) -> the words that reject the question, as the patterns read them, or ''

import { readFileSync } from 'node:fs';

const WORDS = JSON.parse(readFileSync(new URL('./answer-rejections.json', import.meta.url), 'utf8'));
const DROP = new RegExp(WORDS.drop, 'g');
const PATTERNS = WORDS.patterns.map((p) => new RegExp(p));

const plain = (text) => String(text || '').toLowerCase().replace(/[‘’]/g, "'").replace(/\s+/g, ' ').replace(DROP, '').trim();

export function rejectionIn(answer) {
  const text = plain(answer);
  return PATTERNS.map((p) => text.match(p)?.[0]).find(Boolean) || '';
}
