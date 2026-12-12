// live-work — the work a session still has running or queued, across every checkout one writer's records can fall under
// (KIT-T1923). A hook process stands in the repo the session started in or in the submodule a `cd` moved it to, so a
// background agent's roster row lands beside whichever root the dispatch hook ran in, while a Stop hook reads another.
//
//   liveWork(root, opts?) -> { agents, builds, jobs }
//     agents  the live roster rows (lib/live-roster.mjs) of every tree in checkTrees(root), one per agent id
//     builds  the machine build budget's running holds and waiting tickets (scripts/broker/build-slot-store.mjs) whose
//             cwd lies inside one of those trees
//     jobs    the patch broker's queued jobs under one of those trees (target/broker/queue/<id>.json with no result yet;
//             a measurement job never counts)
//   hasLiveWork(root, opts?) -> true when any of the three holds something
//
// opts: { nowMs, slotDir } (tests). A missing folder or unreadable record reads as no work.

import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { alive, readRec, SLOT_PREFIX } from '../../scripts/broker/build-slot-store.mjs';
import { queueDir, slotDir } from '../../scripts/broker/build-slot-dir.mjs';
import { checkTrees } from './check-roots.mjs';
import { liveRosterRows } from './live-roster.mjs';

const BROKER_QUEUE_REL = join('target', 'broker', 'queue');
const BROKER_RESULTS_REL = join('target', 'broker', 'results');
const JOB_EXT = '.json';

const real = (p) => { try { return realpathSync.native(p); } catch { return String(p); } };
const norm = (p) => real(p).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
const within = (dir, tree) => {
  const d = norm(dir);
  const t = norm(tree);
  return !!d && (d === t || d.startsWith(`${t}/`));
};

const names = (dir) => { try { return readdirSync(dir); } catch { return []; } };

function liveAgents(trees, nowMs) {
  const seen = new Set();
  return trees.flatMap((tree) => liveRosterRows(tree, nowMs)).filter((row) => !seen.has(row.id) && seen.add(row.id));
}

function liveBuilds(trees, dir) {
  const records = [
    ...names(queueDir(dir)).map((name) => readRec(join(queueDir(dir), name))),
    ...names(dir).filter((name) => name.startsWith(SLOT_PREFIX)).map((name) => readRec(join(dir, name))),
  ];
  return records.filter((rec) => alive(rec) && trees.some((tree) => within(rec.cwd, tree)));
}

function queuedJobs(tree) {
  const results = join(tree, BROKER_RESULTS_REL);
  return names(join(tree, BROKER_QUEUE_REL))
    .filter((file) => file.endsWith(JOB_EXT) && !existsSync(join(results, file)))
    .map((file) => { try { return JSON.parse(readFileSync(join(tree, BROKER_QUEUE_REL, file), 'utf8')); } catch { return null; } })
    .filter((job) => job && !job.measure);
}

export function liveWork(root, { nowMs = Date.now(), slotDir: dir = slotDir() } = {}) {
  const trees = checkTrees(root);
  return { agents: liveAgents(trees, nowMs), builds: liveBuilds(trees, dir), jobs: trees.flatMap(queuedJobs) };
}

export function hasLiveWork(root, opts) {
  const work = liveWork(root, opts);
  return work.agents.length + work.builds.length + work.jobs.length > 0;
}
