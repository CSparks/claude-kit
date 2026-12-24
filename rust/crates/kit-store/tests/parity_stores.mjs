// The JavaScript answers for the store-root, scan, transcript and reconcile modules (stdin: the fixture's paths).
// parity_stores.rs points the registry, cache and holder variables at its fixture folder before this starts.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { resolveStoreRoot, noStoreMessage, unboundedAiDir, isUnbounded } from '../../../../hooks/lib/unbounded.mjs';
import { frameworkStoreRoot } from '../../../../hooks/lib/framework-store.mjs';
import { storeRootOf, checkoutOfStoreRoot } from '../../../../hooks/lib/store-link.mjs';
import { scanInbox, scanReviewQueue, scanStaleDoingTickets } from '../../../../hooks/lib/closure-scans.mjs';
import { sessionStale } from '../../../../hooks/lib/session.mjs';
import { wipSummary, aheadBehind, remoteWebUrl } from '../../../../hooks/lib/git-state.mjs';
import * as transcripts from '../../../../hooks/lib/subagent-transcript.mjs';
import { reconcileAgents } from '../../../../hooks/lib/agent-reconcile.mjs';

const { game, plain, central, home, rows, now } = JSON.parse(readFileSync(0, 'utf8'));
const sub = join(game, 'engine');
const stale = scanStaleDoingTickets(game, 1000);
const written = [];
const reconciled = reconcileAgents(game, rows, {
  update: (root, id, patch) => written.push([root, id, patch]), nowMs: now, wipOf: () => ['M a'], claudeHome: home, release: () => {},
});

const viaLink = storeRootOf('engine', central);
process.stdout.write(JSON.stringify({
  roots: [resolveStoreRoot(join(game, 'src')), resolveStoreRoot(sub), resolveStoreRoot(plain), frameworkStoreRoot(sub, game)],
  message: noStoreMessage(plain),
  unbounded: [unboundedAiDir(), isUnbounded(game)],
  linked: viaLink,
  checkout: [checkoutOfStoreRoot(viaLink), checkoutOfStoreRoot(game)],
  inbox: scanInbox(game, 0),
  review: scanReviewQueue(game),
  stale: [stale.count, stale.ids],
  session: sessionStale(game),
  wip: wipSummary(game),
  ahead: aheadBehind(game),
  remote: remoteWebUrl(game),
  paths: rows.map((r) => transcripts.transcriptPaths(r, { claudeHome: home })),
  live: rows.map((r) => transcripts.isLive(r, now, { claudeHome: home })),
  inSession: rows.map((r) => transcripts.inSession(r, 's1', { claudeHome: home })),
  stopped: rows.map((r) => transcripts.stoppedByHarness(r, { claudeHome: home })),
  reconciled,
  written,
}));
