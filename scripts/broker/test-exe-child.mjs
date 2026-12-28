// test-exe-child.mjs — starts the copied program for test-exe-copy.mjs and answers its exit code. The window is left as
// the program opens it: hiding it would hide a game `cargo run` starts. Loaded only by the runner itself, so no windowless
// server has this spawn among its code.
//
//   runChild(file, args, cleanup) -> Promise<exit code>; `cleanup`, a path, is deleted when the program ends

import { spawn } from 'node:child_process';
import { rmSync } from 'node:fs';

const EXIT_NOT_STARTED = 126;
const EXIT_SIGNALLED = 101;

export function runChild(file, args, cleanup) {
  return new Promise((done) => {
    const child = spawn(file, args, { stdio: 'inherit' });
    for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => child.kill(sig));
    const end = (code) => {
      if (cleanup) { try { rmSync(cleanup, { force: true }); } catch { /* swept next run */ } }
      done(code);
    };
    child.on('error', () => end(EXIT_NOT_STARTED));
    child.on('exit', (code, signal) => end(code ?? (signal ? EXIT_SIGNALLED : 0)));
  });
}
