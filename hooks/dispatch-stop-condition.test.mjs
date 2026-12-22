#!/usr/bin/env node
// dispatch-stop-condition.test.mjs — KIT-T2170: a brief that orders measuring or tuning with no stop condition draws a
// warning on the dispatch and its dry run; a brief that names one, or orders neither, draws none. Never a block.
// Run: node hooks/dispatch-stop-condition.test.mjs

import { expect, finish, makeRepo, run } from './dispatch-guard-harness.mjs';
import { stopConditionWarning } from './lib/stop-condition.mjs';

const warned = (prompt) => (stopConditionWarning(prompt) ? 1 : 0);
const send = (prompt) => run(makeRepo(), { subagent_type: 'general-purpose', model: 'opus', prompt });

const BRIEF = 'Tune the context model weights and report the best ratio.';
const sent = send(BRIEF);
expect('the dispatch prints the warning', sent.err.includes('no stop condition') ? 1 : 0, 1);
expect('the warning alone does not block', sent.code, 0);
expect('a brief naming a time limit draws none', send(`${BRIEF} Time limit 20 minutes.`).err.includes('no stop condition') ? 1 : 0, 0);
expect('a sweep with no stop is warned', warned('Sweep the block size from 4 to 64.'), 1);
expect('an experiment brief with a stop rule is not', warned('Run the experiment; stop once it beats the baseline by 2%.'), 0);
expect('the stop tag passes', warned(`${BRIEF} [stop: first win over 2%]`), 0);
expect('a run cap passes', warned('Benchmark the coder, at most 6 variants.'), 0);
expect('an order to measure with no stop is warned', warned('Measure decode speed of each variant.'), 1);
expect('a commit sweep is no trial', warned('Run the commit-and-push sweep.'), 0);
expect('a brief that orders neither is not judged', warned('Rename the menu enum and update the callers.'), 0);

finish();
