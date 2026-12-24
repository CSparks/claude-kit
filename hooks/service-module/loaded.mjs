#!/usr/bin/env node
// SessionStart command, one per session: says loudly when the hooks module did not load, for then no hook of served.json runs.
// The module leaves `<service folder>/loaded/<session id>` when it does. A module that stops working later is not seen here.

import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const WAIT_MS = 5000;
const LOOK_EVERY_MS = 50;
const KEEP_MS = 7 * 24 * 60 * 60 * 1000;

function serviceDir(env = process.env) {
  return env.CLAUDE_KIT_HOOK_SERVICE_DIR || join(env.CLAUDE_HOME || join(homedir(), '.claude'), 'claude-kit-hook-service');
}

function dropOld(dir) {
  for (const name of readdirSync(dir)) {
    const file = join(dir, name);
    if (Date.now() - statSync(file).mtimeMs > KEEP_MS) rmSync(file, { force: true });
  }
}

async function appears(file) {
  for (let waited = 0; waited < WAIT_MS; waited += LOOK_EVERY_MS) {
    if (existsSync(file)) return true;
    await new Promise((done) => setTimeout(done, LOOK_EVERY_MS));
  }
  return existsSync(file);
}

const { session_id } = JSON.parse(readFileSync(0, 'utf8'));
const dir = join(serviceDir(), 'loaded');
mkdirSync(dir, { recursive: true });
if (!(await appears(join(dir, session_id)))) {
  const served = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), 'served.json'), 'utf8'));
  const text = `KIT GATES OFF: the kit's in-process hooks module did not load in this session, so these hooks do not run: ${served.map((row) => row.script).join(', ')}. Start a new session; if it repeats, report it as a kit bug.`;
  process.stdout.write(JSON.stringify({ systemMessage: text, hookSpecificOutput: { hookEventName: 'SessionStart', additionalContext: `${text} Tell the maintainer before any other work.` } }));
}
dropOld(dir);
