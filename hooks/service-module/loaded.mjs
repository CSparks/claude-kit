#!/usr/bin/env node
// SessionStart command: says loudly when the hooks module did not load, for then no kit hook runs at all. The module leaves
// `<service folder>/loaded/<session id>` at every start of a session; the file is removed here, so each start needs its own. A
// module that stops working later is not seen here, and nothing is said where Claude Code runs no hooks of any kind.

import { mkdirSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const WAIT_MS = 5000;
const LOOK_EVERY_MS = 50;
/** An older one is of an earlier start. The module may wait for the service in between, 15 minutes at most (client.js). */
const FRESH_MS = 16 * 60 * 1000;

function serviceDir(env = process.env) {
  return env.CLAUDE_KIT_HOOK_SERVICE_DIR || join(env.CLAUDE_HOME || join(homedir(), '.claude'), 'claude-kit-hook-service');
}

/** The age of a file, undefined when it is not there. */
function ageOf(file) {
  const stat = statSync(file, { throwIfNoEntry: false });
  return stat && Date.now() - stat.mtimeMs;
}

async function appears(file) {
  for (let waited = 0; ; waited += LOOK_EVERY_MS) {
    if (ageOf(file) < FRESH_MS) return true;
    if (waited >= WAIT_MS) return false;
    await new Promise((done) => setTimeout(done, LOOK_EVERY_MS));
  }
}

const { session_id } = JSON.parse(readFileSync(0, 'utf8'));
const dir = join(serviceDir(), 'loaded');
if (statSync(dir, { throwIfNoEntry: false })?.isFile()) rmSync(dir);
mkdirSync(dir, { recursive: true });
if (await appears(join(dir, session_id))) {
  rmSync(join(dir, session_id), { force: true, recursive: true });
} else {
  const text = "KIT GATES OFF: the kit's in-process hooks module did not load in this session, so no kit hook runs: no tool call, commit or questionnaire is checked, no agent is briefed, and the end of a turn passes no gate. Start a new session; if it repeats, report it as a kit bug.";
  process.stdout.write(JSON.stringify({ systemMessage: text, hookSpecificOutput: { hookEventName: 'SessionStart', additionalContext: `${text} Tell the maintainer before any other work.` } }));
}
for (const name of readdirSync(dir)) {
  if (ageOf(join(dir, name)) > FRESH_MS) rmSync(join(dir, name), { force: true, recursive: true });
}
