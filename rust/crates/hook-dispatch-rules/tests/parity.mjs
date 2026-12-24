// Answers of the JavaScript originals for tests/parity.rs: reads one request on stdin, prints one JSON object.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const hooks = process.argv[2];
const load = (rel) => import(pathToFileURL(join(hooks, rel)).href);

const orders = await load('dispatch-readonly-orders.mjs');
const restore = await load('dispatch-path-restore.mjs');
const background = await load('dispatch-background-run.mjs');
const seeds = await load('dispatch-seeds.mjs');
const tests = await load('dispatch-tests.mjs');
const ui = await load('dispatch-ui.mjs');
const lessons = await load('dispatch-lessons.mjs');
const decisions = await load('dispatch-decisions.mjs');
const brief = await load('dispatch-brief.mjs');
const stems = await load('lib/stems.mjs');
const shared = await load('lib/shared-run.mjs');
const cites = await load('lib/commit-cite-keys.mjs');
const ready = await load('lib/question-ready.mjs');
const alone = await load('lib/question-standalone.mjs');
const clauses = await load('lib/question-clause-grounding.mjs');
const lineup = await load('../scripts/model-lineup.mjs');
const protocol = await load('lib/gate-protocol.mjs');

const request = JSON.parse(readFileSync(0, 'utf8'));
const match = (found) => (found ? [found.noun, found.sizing] : null);
const prompts = request.prompts.map((prompt, i) => {
  const next = request.prompts[(i + 1) % request.prompts.length];
  return {
    runOrders: orders.readOnlyOrders(prompt),
    writeOrders: orders.readOnlyWriteOrders(prompt),
    ordersBlock: orders.readOnlyOrdersBlock({ type: 'claude-kit:analyst', prompt, footer: 'F' }),
    pathRestore: restore.pathRestoreBlock({ prompt, footer: 'F' }),
    background: background.backgroundRunBlock({ prompt, footer: 'F' }),
    seedsNamed: seeds.seedsNamed(prompt),
    procedural: seeds.procedural(prompt),
    critique: seeds.critiqueOrder(prompt),
    testRuns: tests.testRunOrders(prompt),
    wholeSuite: tests.wholeSuiteOrders(prompt),
    ui: match(ui.uiMatch(prompt)),
    uiStrict: match(ui.uiMatch(prompt, { strictOnly: true })),
    lessons: lessons.lessonsWork(prompt),
    gate: decisions.touchesGate(prompt),
    variant: brief.isVariant(prompt),
    stems: [...stems.stemWords(prompt)],
    run: shared.longestSharedRun(prompt, next),
    cites: cites.citedKeys(prompt),
    ready: ready.readinessProblems(prompt, [{ header: 'H', question: next }], { answered: false }).map((p) => [p.part, p.wanted]),
    alone: alone.standaloneProblems([{ question: prompt, options: [{ label: 'L', description: next }] }]).map((p) => [p.header, p.place, p.why]),
  };
});

const docs = request.docs;
const nearest = (m) => [m.id, m.tier, m.score, m.clause, m.stems, m.headers];
const miss = (m) => [m.id, m.score, m.clause, m.stems, m.rare];

process.stdout.write(JSON.stringify({
  prompts,
  clauses: request.docs.map((doc) => clauses.numberedClauses(doc.text).map((c) => [c.n, c.clause])),
  closest: clauses.closestDecisions(docs, request.questions, '').map(nearest),
  misses: clauses.clauseMisses(docs, request.questions, '').map(miss),
  versions: request.models.map((id) => { const v = lineup.modelVersion(id); return v ? [v.family, v.version, v.label] : null; }),
  gates: Object.fromEntries(Object.keys(protocol.GATES).map((name) => [name, protocol.gateText(name)])),
  digest: protocol.gateDigest(),
}));
