// unserved-session: a Claude Code session in which no kit hook runs is told so by the commands it still runs (KIT-T2455).
// A hook cannot say that hooks are off, so every kit command (q, t, cap) looks for the mark the hook service leaves for each
// session it hears from (rust/crates/hook-riders/src/gates_off_notice.rs). A session's own prompt leaves the mark before its
// first command can run; a session without one was never heard from.
//
//   unservedNotice({ env, home, now }) -> the notice, or '' for a session heard from, outside Claude Code, on a machine whose
//                                         service has marked nothing yet, or within TOLD_AGAIN_MS of the last one
//   tellUnserved()                     -> writes it to stderr; never throws

import { statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const SERVED_DIR = 'claude-kit-served';
const WATCH_STAMP = 'watch-since';
const TOLD_PREFIX = 'told-';
const TOLD_AGAIN_MS = 10 * 60 * 1000;
const SESSION_ID = /^[\w-]+$/;

const ageMs = (file, now) => {
  const stat = statSync(file, { throwIfNoEntry: false });
  return stat ? now - stat.mtimeMs : undefined;
};

export function unservedNotice({ env = process.env, home = homedir(), now = Date.now() } = {}) {
  const session = env.CLAUDE_CODE_SESSION_ID || '';
  const dir = join(env.CLAUDE_HOME || join(home, '.claude'), SERVED_DIR);
  if (!SESSION_ID.test(session) || ageMs(join(dir, WATCH_STAMP), now) === undefined || ageMs(join(dir, session), now) !== undefined) return '';
  const told = join(dir, `${TOLD_PREFIX}${session}`);
  if (ageMs(told, now) < TOLD_AGAIN_MS) return '';
  writeFileSync(told, '');
  return 'KIT GATES OFF in this session: the hook service has never heard from it, so no kit hook runs here: no call, commit, questionnaire or reply is checked, and no ruling is put before you. '
    + 'Tell the maintainer in your next reply, before anything else: exit this session and run `claude --resume`. Until then hold every standing rule by hand, start no agent that writes files, '
    + 'and if you are such an agent, change nothing and report this to the agent that started you.';
}

export function tellUnserved() {
  try {
    const notice = unservedNotice();
    if (notice) process.stderr.write(`${notice}\n`);
  } catch {
    /* the command itself still runs */
  }
}
