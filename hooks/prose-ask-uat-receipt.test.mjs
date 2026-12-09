// prose-ask, the UAT receipt invitation (KIT-T1874, KIT-T1875): a closing UAT receipt that names what he runs and what he
// does may end with an open invitation to report what he sees; options, a pick, "Which do you want", "your call", "up to
// you", "want me to", or the invitation anywhere but the closing receipt still block. One case per phrase.
// Run: node hooks/prose-ask-uat-receipt.test.mjs

import { cleanup, reporter } from './test-harness.mjs';
import { proseAsks } from './lib/prose-ask.mjs';

const { ok, done } = reporter('prose-ask-uat-receipt');
const BODY = 'The stairs now light from the landing window and the front door opens inward.';
const RECEIPT = 'To try it: run `cargo run -p road-generator -- --walk-in`, walk through a front door and climb the stairs';
const reply = (...paragraphs) => paragraphs.join('\n\n');
const passes = (text) => proseAsks(text).length === 0;

try {
  const ALLOWED = [
    ['tell me what looks wrong or right', `${RECEIPT}, and tell me what looks wrong or right.`],
    ['tell me how it feels', `${RECEIPT}, then tell me how the stair feels.`],
    ['let me know what looks off', `${RECEIPT}. Let me know what looks off.`],
    ['tell me where it breaks', `${RECEIPT}, and tell me where it breaks.`],
    ['tell me whether the light reads', `${RECEIPT}; tell me whether the light reads as daylight.`],
    ['report what looks wrong (no ask phrase)', `${RECEIPT}, and report what looks wrong.`],
  ];
  for (const [name, receipt] of ALLOWED) ok(`allowed: ${name}`, passes(reply(BODY, receipt)), proseAsks(reply(BODY, receipt)).join(' | '));

  const BLOCKED = [
    ['"Which do you want" closing question', reply(BODY, `${RECEIPT}, and tell me what looks wrong. Which do you want next, the attic or the cellar?`)],
    ['named options', reply(BODY, 'Option A: build the attic. Option B: build the cellar.', `${RECEIPT}, and tell me what looks wrong.`)],
    ['lettered options', reply(BODY, 'A) the attic\nB) the cellar', `${RECEIPT}, and tell me what looks wrong.`)],
    ['numbered options with a pick', reply(BODY, '1. the attic\n2. the cellar\nI\'d pick the attic.', `${RECEIPT}, and tell me what looks wrong.`)],
    ['"your call"', reply(BODY, `${RECEIPT}, and tell me what looks wrong. The cellar is your call.`)],
    ['"up to you"', reply(BODY, `${RECEIPT}, and tell me what looks wrong. The cellar is up to you.`)],
    ['"want me to"', reply(BODY, `${RECEIPT}, and tell me what looks wrong. Want me to start the cellar?`)],
    ['the invitation outside the closing receipt', reply('Tell me what looks wrong in the hall.', BODY, `${RECEIPT}.`)],
    ['a receipt that names nothing to run', reply(BODY, 'Tell me what looks wrong or right.')],
    ['"tell me" asking for a decision, not what he sees', reply(BODY, `${RECEIPT}, and tell me to start the cellar.`)],
  ];
  for (const [name, text] of BLOCKED) ok(`still blocks: ${name}`, !passes(text), text);
} finally {
  cleanup();
}
done();
