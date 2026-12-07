// run-limit-clock.mjs — the time limit of a detached run counts the time its command runs, not the time its build waits in
// the queue (KIT-T1804). Each tick adds the time since the last one to the wait while `waiting()` holds, and tells when the run
// has used `limitMs` apart from that wait.
//
//   limitClock({ limitMs, waiting, now? }) -> { tick() -> true once the running time reached limitMs, waitedMs(), waitedS() }

const MS_PER_SECOND = 1000;

export function limitClock({ limitMs, waiting, now = Date.now }) {
  const began = now();
  let last = began;
  let waited = 0;
  return {
    tick() {
      const t = now();
      if (waiting()) waited += t - last;
      last = t;
      return t - began - waited >= limitMs;
    },
    waitedMs: () => waited,
    waitedS: () => Math.round(waited / MS_PER_SECOND),
  };
}
