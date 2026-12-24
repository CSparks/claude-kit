// Refusals of the JavaScript originals for tests/blocks.rs: reads one request on stdin, prints one JSON array.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const hooks = process.argv[2];
const load = (rel) => import(pathToFileURL(join(hooks, rel)).href);

const seeds = await load('dispatch-seeds.mjs');
const ui = await load('dispatch-ui.mjs');
const tests = await load('dispatch-tests.mjs');
const lessons = await load('dispatch-lessons.mjs');
const conformance = await load('dispatch-conformance.mjs');
const escalation = await load('dispatch-escalation.mjs');
const decisions = await load('dispatch-decisions.mjs');
const framework = await load('dispatch-framework.mjs');
const rulings = await load('dispatch-rulings.mjs');
const brief = await load('dispatch-brief.mjs');
const difficulty = await load('dispatch-difficulty.mjs');
const tree = await load('dispatch-tree-project.mjs');
const label = await load('lib/dispatch-label.mjs');

const request = JSON.parse(readFileSync(0, 'utf8'));
const { root, transcript, now } = request;
const footer = 'F';
const attempt = (run) => {
  try {
    return run() ?? null;
  } catch (e) {
    return `throws: ${e.message}`;
  }
};

process.stdout.write(JSON.stringify(request.calls.map(({ input, cites }) => {
  const prompt = input.prompt;
  const call = { root, input, prompt, footer };
  const problems = attempt(() => label.labelProblems(root, input, {}));
  return {
    seeds: attempt(() => seeds.seedsBlock(call)),
    ui: attempt(() => ui.uiBlock(call)),
    tests: attempt(() => tests.testsBlock(call)),
    lessons: attempt(() => lessons.lessonsBlock(call)),
    conformance: attempt(() => conformance.conformanceBlock(call)),
    escalation: attempt(() => escalation.escalationBlock({ ...call, readOnly: false })),
    escalationReadOnly: attempt(() => escalation.escalationBlock({ ...call, readOnly: true })),
    decisions: attempt(() => decisions.decisionsBlock(call)),
    framework: attempt(() => framework.frameworkBlock(call)),
    rulings: attempt(() => rulings.rulingsBlock(call)),
    brief: cites ? attempt(() => brief.briefBlock(call)) : null,
    warned: attempt(() => difficulty.difficultyCheck({ ...call, now })),
    enforced: attempt(() => difficulty.difficultyCheck({ ...call, transcriptPath: transcript, now })),
    tree: attempt(() => tree.treeProjectBlock(call)),
    label: Array.isArray(problems) && problems.length ? label.labelBlockText(problems) : null,
  };
})));
