// lanes — runs a list of hook scripts through shared processes, each script with its own time limit and result (KIT-T2257).
//
//   runInLanes(checks, { input, laneFile, endBy, stallMs?, bootMs? }) -> Promise<[result]>, one per check in the order given
//     checks: [{ file, limitMs }]; input: the payload text; laneFile: the script of the shared process (hooks/shell-checks.mjs);
//     endBy: the time (ms since 1970) every check is over, whatever its own limit
//     result: { status, stdout, stderr, ms }, as spawnSync gives it: a check ended at its limit carries error.code ETIMEDOUT and
//     status null, one whose process died carries that process's status or signal. unstarted: true marks a check no lane could take
//
// One lane runs the checks one after another. A check that holds its lane past stallMs is left with it: the next lane takes the
// checks that wait, and past MAX_SHARED_LANES each waiting check gets a lane of its own, so stalls never add up. A lane that ends
// charges only the check it was running. A lane that does not start leaves the waiting checks unstarted.

import { spawn } from 'node:child_process';
import { DEFAULT_LIMIT_MS } from '../../../lib/hook-limits.mjs';

export const STALL_MS = 4000;
const MAX_SHARED_LANES = 4;

const timeoutError = (file) => Object.assign(new Error(`${file} ETIMEDOUT`), { code: 'ETIMEDOUT' });

function parsed(line) {
  try {
    return JSON.parse(line);
  } catch {
    return null;
  }
}

class Pool {
  constructor(checks, options, resolve) {
    Object.assign(this, { checks, options, resolve });
    this.results = new Array(checks.length);
    this.waiting = checks.map((_, i) => i);
    this.lanes = new Set();
    this.opened = 0;
    this.settled = 0;
  }

  get done() {
    return this.settled === this.checks.length;
  }

  settle(index, result) {
    this.results[index] = result;
    this.settled += 1;
    if (!this.done) return;
    for (const lane of this.lanes) lane.close();
    this.resolve(this.results);
  }

  open() {
    this.opened += 1;
    this.lanes.add(new Lane(this));
  }

  /** A lane is held or gone: the checks that wait go to other lanes. */
  passOn() {
    const lanes = this.opened < MAX_SHARED_LANES ? Math.min(1, this.waiting.length) : this.waiting.length;
    for (let i = 0; i < lanes; i++) this.open();
  }

  giveUp() {
    while (this.waiting.length) this.settle(this.waiting.shift(), { unstarted: true });
  }
}

class Lane {
  constructor(pool) {
    this.pool = pool;
    this.index = -1;
    this.startedAt = 0;
    this.ready = false;
    this.held = false;
    this.over = false;
    this.buffer = '';
    this.stderr = '';
    this.child = spawn(process.execPath, [pool.options.laneFile], { cwd: process.cwd(), env: process.env, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
    this.listen();
    const { bootMs = DEFAULT_LIMIT_MS, endBy } = pool.options;
    this.limit = setTimeout(() => this.failToStart(), Math.max(1, Math.min(bootMs, endBy - Date.now())));
    this.send({ input: pool.options.input });
  }

  listen() {
    const { child } = this;
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk) => this.read(chunk));
    child.stderr.on('data', (chunk) => { this.stderr += chunk; });
    child.stdin.on('error', () => { /* a lane that is gone is handled when it closes */ });
    child.on('error', (error) => this.died(null, null, error));
    child.on('close', (status, signal) => this.died(status, signal));
  }

  send(message) {
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
  }

  read(chunk) {
    this.buffer += chunk;
    for (let end = this.buffer.indexOf('\n'); end >= 0 && !this.over; end = this.buffer.indexOf('\n')) {
      const line = this.buffer.slice(0, end);
      this.buffer = this.buffer.slice(end + 1);
      const message = parsed(line);
      // Text no check could send through its own output, such as a grandchild writing to this process's stdout.
      if (!message) this.stderr += `${line}\n`;
      else if (message.ready) this.started();
      else this.finished(message);
    }
  }

  started() {
    this.clearTimers();
    this.ready = true;
    this.next();
  }

  next() {
    const { pool } = this;
    if (this.held || !pool.waiting.length) {
      this.close();
      return;
    }
    this.index = pool.waiting.shift();
    this.startedAt = Date.now();
    const { file, limitMs } = pool.checks[this.index];
    this.limit = setTimeout(() => this.endAtLimit(file), Math.max(1, Math.min(limitMs, pool.options.endBy - this.startedAt)));
    this.stall = setTimeout(() => {
      this.held = true;
      pool.passOn();
    }, pool.options.stallMs ?? STALL_MS);
    this.send({ run: file });
  }

  take(result) {
    const { index } = this;
    this.index = -1;
    this.pool.settle(index, { stdout: '', ...result, ms: Date.now() - this.startedAt });
  }

  finished(message) {
    this.clearTimers();
    this.take({ ...message, stderr: this.stderr + message.stderr });
    this.stderr = '';
    this.next();
  }

  endAtLimit(file) {
    this.kill();
    if (!this.held) this.pool.passOn();
    this.take({ status: null, signal: 'SIGKILL', stderr: this.stderr, error: timeoutError(file) });
  }

  failToStart() {
    this.kill();
    this.pool.giveUp();
  }

  died(status, signal, error) {
    if (this.over) return;
    this.leave();
    if (!this.ready) this.pool.giveUp();
    if (this.index < 0) return;
    if (!this.held) this.pool.passOn();
    this.take({ status, signal, stderr: this.stderr, ...(error ? { error } : {}) });
  }

  clearTimers() {
    clearTimeout(this.limit);
    clearTimeout(this.stall);
  }

  leave() {
    this.over = true;
    this.clearTimers();
    this.pool.lanes.delete(this);
  }

  kill() {
    this.leave();
    this.child.kill('SIGKILL');
  }

  /** The lane ends by itself once its stdin ends. */
  close() {
    this.leave();
    this.child.stdin.end();
  }
}

export function runInLanes(checks, options) {
  return new Promise((resolve) => {
    const pool = new Pool(checks, options, resolve);
    if (checks.length) pool.open();
    else resolve([]);
  });
}
