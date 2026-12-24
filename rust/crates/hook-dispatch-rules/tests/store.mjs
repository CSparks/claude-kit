// Answers of the JavaScript originals for tests/store.rs: reads one request on stdin, prints one JSON object.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const hooks = process.argv[2];
const load = (rel) => import(pathToFileURL(join(hooks, rel)).href);

const { storeDocs } = await load('lib/store-docs.mjs');
const { foreignCiteProblem } = await load('lib/commit-cite-keys.mjs');
const { capabilityStatus } = await load('../scripts/model-lineup.mjs');
const stale = await load('lib/capability-stale.mjs');
const { readLadder } = await load('../scripts/dispatch-ladder.mjs');

const request = JSON.parse(readFileSync(0, 'utf8'));
const { root, now } = request;
const reading = (kit) => {
  try {
    readLadder(kit);
    return 'reads';
  } catch {
    return 'throws';
  }
};
const at = new Date(now);
const status = capabilityStatus(undefined, now);
const notice = stale.staleNotice(stale.staleState(status) || 'near', status, at);

process.stdout.write(JSON.stringify({
  noTable: reading(request.missing),
  docs: storeDocs(root).map((d) => [d.id, d.kind, d.title, [...(d.replaced || [])]]),
  cites: request.commits.map(([changed, command]) => foreignCiteProblem(root, changed, command)),
  status: [status.stale, status.reasons, status.ageDays, status.asOf, status.oldestJob, status.refreshDays, status.newestKnown, status.newerThanAliases],
  blocks: request.inputs.map((input) => stale.staleBlock({ root, input, prompt: input.prompt, footer: 'F', now: at })),
  notice: [notice.forChris, notice.forSession],
}));
