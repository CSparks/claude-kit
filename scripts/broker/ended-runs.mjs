// ended-runs.mjs — `builds --ended [N]`: the last N ended runs of this checkout and its super and submodules, oldest
// first, one line each: run id, verdict (exit<N>|timeout|cancelled|queued-timeout), time taken, agent, command cut short.
// Read from <root>/target/broker/finished.log and each run's record (KIT-T2542).
//
//   runEnded(argv, cwd) -> exit code, printing the list

import { join } from 'node:path';
import { readRun, runRoots } from './detached-run.mjs';
import { readFinished } from './finished-log.mjs';

const DEFAULT_COUNT = 10;
const COMMAND_CHARS = 70;
const EXIT_USAGE = 64;
const MS_PER_SECOND = 1000;

const cut = (command) => {
  const flat = String(command).replace(/\s+/g, ' ').trim();
  return flat.length > COMMAND_CHARS ? `${flat.slice(0, COMMAND_CHARS)}...` : flat;
};

function line({ root, job, verdict, agent }) {
  const record = readRun(root, job);
  const taken = record?.endedAt ? Math.round((Date.parse(record.endedAt) - Date.parse(record.startedAt)) / MS_PER_SECOND) : '-';
  return `${job}  ${verdict}  ${taken} s  ${agent || '-'}  ${record ? cut(record.command) : '-'}`;
}

export function runEnded(argv, cwd = process.cwd()) {
  const given = argv[argv.indexOf('--ended') + 1];
  const count = given === undefined ? DEFAULT_COUNT : Number(given);
  if (!Number.isInteger(count) || count < 1) {
    console.error('usage: builds --ended [N]  (the last N ended runs, default 10)');
    return EXIT_USAGE;
  }
  const roots = runRoots(cwd);
  const ended = roots.flatMap((root) => readFinished(join(root, 'target', 'broker')).filter((e) => e.job.startsWith('run-')).map((e) => ({ ...e, root })));
  ended.sort((a, b) => a.ts.localeCompare(b.ts));
  console.log(ended.length ? ended.slice(-count).map(line).join('\n') : `builds --ended: no ended runs recorded under ${roots.join(', ')}`);
  return 0;
}
