// q-server-watch.mjs — ends a q server whose one request never does. A server stuck in synchronous code answers nobody
// and cannot be asked to stop, so a second thread watches the time its request began.
//
//   watchRequests(limitMs) -> { began(), ended() }: called by the server around each request

import { isMainThread, Worker, workerData } from 'node:worker_threads';

const CHECKS_PER_LIMIT = 5;

export function watchRequests(limitMs) {
  const since = new BigInt64Array(new SharedArrayBuffer(BigInt64Array.BYTES_PER_ELEMENT));
  new Worker(new URL(import.meta.url), { workerData: { since, limitMs } }).unref();
  return {
    began: () => Atomics.store(since, 0, BigInt(Date.now())),
    ended: () => Atomics.store(since, 0, 0n),
  };
}

if (!isMainThread && workerData?.since) {
  const { since, limitMs } = workerData;
  setInterval(() => {
    const began = Number(Atomics.load(since, 0));
    if (began && Date.now() - began > limitMs) process.kill(process.pid, 'SIGKILL');
  }, limitMs / CHECKS_PER_LIMIT);
}
