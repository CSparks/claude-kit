// open-work — the signed work a session may not go idle on (KIT-T1889, RDG-D276, RDG-D277): the loop rulings listed in
// .ai/config.yml `loop_rulings` that are still in force (a decision file of that id exists and no decision supersedes it
// whole; an amended part leaves it in force). Signed tickets stay a notice (orient/signed-not-built.mjs, KIT-D132).
//   openLoops(root) -> [id]
//   toldToStop(text) -> true when his message tells the session to stop or pause ("don't stop", "good night" and a
//                       question such as "why did you stop now?" do not)

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { supersededIds } from '../../lib/superseded-decisions.mjs';
import { loopRulings } from '../../lib/stop-rules-config.mjs';

const TOLD_TO_STOP = /^\s*(?:ok(?:ay)?,?\s+)?(?:please\s+)?(?:stop|pause|halt)\b|\b(?:you can|please) (?:stop|pause)\b|\bstop (?:the loop|now|here)\b/i;
const NEGATED = /\b(?:don'?t|do not|never|not|no)\s+(?:\w+\s+)?(?:stop|pause|halt)/i;
const QUESTION = /\?\s*$/;

export const toldToStop = (text) => {
  const said = String(text || '').trim();
  return TOLD_TO_STOP.test(said) && !NEGATED.test(said) && !QUESTION.test(said);
};

function decisionTexts(root) {
  const dir = join(root, '.ai', 'decisions');
  try {
    return readdirSync(dir).filter((f) => f.endsWith('.md')).map((f) => ({ file: f, text: readFileSync(join(dir, f), 'utf8') }));
  } catch {
    return [];
  }
}

export function openLoops(root) {
  const wanted = loopRulings(root);
  if (!wanted.length) return [];
  const decisions = decisionTexts(root);
  const retired = supersededIds(decisions.map((d) => d.text));
  const present = (id) => decisions.some((d) => d.file.startsWith(`${id}-`) || d.file === `${id}.md`);
  return wanted.filter((id) => present(id) && !retired.has(id));
}
