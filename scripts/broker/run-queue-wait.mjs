// run-queue-wait.mjs — the core-queue wait of a `builds --run` (KIT-T2065). A run's builds may wait for cores up to the run's
// own limit, apart from it (KIT-T1804), and a run still queued says so in `builds --result`, with how long it has waited and
// how long it may.
//
//   queuedText(record, waitedMs) -> the line describeRun prints while a build of the run waits for cores

const MS_PER_SECOND = 1000;

export const queuedText = (record, waitedMs) =>
  `  queued for cores for ${Math.round(waitedMs / MS_PER_SECOND)} s: a build of this run waits up to ${record.limitS} s for cores, not counted in the limit (\`builds\` shows the queue and its reason now)`;
