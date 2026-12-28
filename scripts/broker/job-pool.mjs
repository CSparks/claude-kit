// job-pool.mjs — the job tokens of one build, held by `kit-build pool` (rust/crates/kit-build/src/job_pool.rs) so that the
// build's width can change while cargo runs. Windows only, as the pool is.
//
//   openJobPool({ cores, ceiling, program? }) -> Promise of { env, resize(cores), close() }, or null where there is nothing
//     to grow into or no pool can be made: the build then keeps the width it was granted
//   buildsWait(dir?) -> whether a queued build waits for cores rather than for a folder, an edit or a shared build
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { RUST_RUNNER } from './build-env.mjs';
import { snapshot } from './build-slot-store.mjs';
import { behindSameFolder, lockHolder } from './build-wait-reason.mjs';
import { parkedOn } from './build-window-gate.mjs';
import { widthMode } from './build-width.mjs';

export function buildsWait(state = snapshot()) {
  const mode = widthMode();
  const line = state.waiting.filter((t) => !parkedOn(t));
  return line.some((t) => !lockHolder(t, state.holds, mode) && !behindSameFolder(line, t, mode));
}

export function openJobPool({ cores, ceiling, program = RUST_RUNNER }) {
  if (process.platform !== 'win32' || ceiling <= cores) return Promise.resolve(null);
  return new Promise((done) => {
    const holder = spawn(program, ['pool', String(cores), String(ceiling)], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
    holder.on('error', () => done(null));
    holder.on('exit', () => done(null));
    holder.stdin.on('error', () => {});
    createInterface({ input: holder.stdout }).once('line', (makeflags) => done({
      env: { CARGO_MAKEFLAGS: makeflags },
      resize: (width) => { holder.stdin.write(`${width}\n`); },
      close: () => { holder.stdin.end(); },
    }));
  });
}
