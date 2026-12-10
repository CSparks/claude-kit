// prose-ask label (KIT-T1898): "Waiting on you" naming a UI panel (the subject of a sentence about the layout, or set off in bold or
// single quotes as a label) is not a wait on the maintainer; a wait addressed to him still blocks, in a sentence or as a rollup
// heading with items. Run: node hooks/prose-ask-label.test.mjs

import { reporter } from './test-harness.mjs';
import { proseAskMatches } from './lib/prose-ask.mjs';

const { ok, done } = reporter('prose-ask-label');

const PASSES = [
  '- **Overview:** Waiting on you is large and first.',
  'Waiting on you is the first panel and stays pinned.',
  'The page puts the **Waiting on you** panel first.',
  'The page puts _Waiting on you_ first, then the tickets.',
  "The Overview shows 'Waiting on you' first, then the tickets.",
  'The count beside **Waiting on you**, in red, is the open questions.',
];
const BLOCKS = [
  "I'm waiting on you.",
  'Still waiting on you for the go-ahead.',
  '**Waiting on you** — approve the plan before I build.',
  '**Waiting on you:**\n- approve the plan',
  '## Waiting on you\n1. pick the lane',
  '**Let me know** if that works.',
  'Waiting on you to decide.',
];

for (const sentence of PASSES) ok(`passes: ${sentence}`, proseAskMatches(sentence).length === 0, JSON.stringify(proseAskMatches(sentence)));
for (const sentence of BLOCKS) ok(`blocks: ${sentence}`, proseAskMatches(sentence).length > 0);

done();
