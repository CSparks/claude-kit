// check-sandbox — runs one hook script inside this process as if it had one of its own (KIT-T2257). The script file is imported
// unchanged. While it runs, process.exit, stdout, stderr, stdin, argv and the exit listeners it adds are its own; what a check
// still does after it exited is dropped, so it cannot reach the output of the next one.
//
//   openSandbox()              takes over the process-wide pieces, once per process
//   runCheck(file, input)      -> Promise<{ status, stdout, stderr }>: `input` is the payload text the script reads from stdin. A
//                                 script that throws ends with status 1 and its stack on stderr, as node ends it. One that never
//                                 exits is over when the event loop runs dry, so the caller must hold no ref'd handle meanwhile. A
//                                 script is imported once per process, so a process runs each check once

import { AsyncLocalStorage } from 'node:async_hooks';
import { Readable, Writable } from 'node:stream';
import { inspect } from 'node:util';
import { pathToFileURL } from 'node:url';
import { ExitSignal, isExitSignal } from '../../../lib/exit-signal.mjs';

const CRASH_STATUS = 1;
// The status node gives a script whose top-level await never settles.
const UNSETTLED_STATUS = 13;
const STREAMS = ['stdout', 'stderr'];
const runs = new AsyncLocalStorage();
const exitListeners = () => process.rawListeners('exit');
let latest = null;
let ownListeners = [];

const running = () => runs.getStore() || latest;

function captured(name) {
  const stream = new Writable({
    decodeStrings: true,
    write(chunk, _encoding, done) {
      const run = running();
      if (run && !run.ended) run[name].push(chunk);
      done();
    },
  });
  Object.defineProperty(stream, 'bytesWritten', { get: () => (running()?.[name] || []).reduce((sum, chunk) => sum + chunk.length, 0) });
  return stream;
}

const textOf = (chunks) => Buffer.concat(chunks).toString('utf8');

function finish(run, status) {
  if (run.ended) return;
  // The script's own exit listeners speak last, before its output is closed.
  const listeners = exitListeners().filter((listener) => !ownListeners.includes(listener));
  for (const listener of listeners) process.removeListener('exit', listener);
  try {
    for (const listener of listeners) listener.call(process, status);
  } catch (error) {
    run.stderr.push(Buffer.from(crashText(error)));
    run.status = CRASH_STATUS;
  }
  run.ended = true;
  run.done({ status: run.status ?? status, stdout: textOf(run.stdout), stderr: textOf(run.stderr) });
}

const crashText = (error) => `${inspect(error)}\n\nNode.js ${process.version}\n`;

function crash(error) {
  if (isExitSignal(error)) return;
  const run = running();
  if (!run || run.ended) return;
  run.stderr.push(Buffer.from(crashText(error)));
  finish(run, CRASH_STATUS);
}

// The event loop ran dry: the script is over with no exit of its own, or it waits for something that can never come.
function ranDry() {
  if (!latest || latest.ended) return;
  finish(latest, latest.loaded ? Number(process.exitCode ?? 0) : UNSETTLED_STATUS);
}

export function openSandbox() {
  ownListeners = exitListeners();
  process.on('beforeExit', ranDry);
  process.exit = (code) => {
    const status = Number(code ?? process.exitCode ?? 0);
    const run = running();
    if (run) finish(run, status);
    throw new ExitSignal(status);
  };
  for (const name of STREAMS) {
    const stream = captured(name);
    Object.defineProperty(process, name, { configurable: true, enumerable: true, get: () => stream });
  }
  Object.defineProperty(process, 'stdin', { configurable: true, enumerable: true, get: () => Readable.from([Buffer.from(running()?.input || '')]) });
  process.on('uncaughtException', crash);
  process.on('unhandledRejection', crash);
}

export function runCheck(file, input) {
  return new Promise((done) => {
    const run = { input, stdout: [], stderr: [], loaded: false, ended: false, done };
    latest = run;
    process.exitCode = undefined;
    process.argv = [process.execPath, file];
    // A script may have put its own writer on a stream and crashed before it took it off.
    for (const name of STREAMS) delete process[name].write;
    runs.run(run, () => import(pathToFileURL(file).href).then(() => { run.loaded = true; }, crash));
  });
}
