// unserved-session: a Claude Code session in which no kit hook runs is told so by the commands it still runs (KIT-T2455).
// A hook cannot say that hooks are off, so every kit command (q, t, cap) looks for the mark the hook service leaves for each
// session it hears from, anew before each shell call (rust/crates/hook-riders/src/gates_off_notice.rs). No mark, or one older
// than any call can last, is a session that never loaded the hooks module or lost it. rust/crates/kit-q/src/unserved.rs is the
// same for q.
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
/** Above the longest foreground shell call of Claude Code, ten minutes. */
const MARK_HOLDS_MS = 15 * 60 * 1000;
const TOLD_AGAIN_MS = 24 * 60 * 60 * 1000;
const SESSION_ID = /^[\w-]+$/;

const ageMs = (file, now) => {
  const stat = statSync(file, { throwIfNoEntry: false });
  return stat ? now - stat.mtimeMs : undefined;
};

export function unservedNotice({ env = process.env, home = homedir(), now = Date.now() } = {}) {
  const session = env.CLAUDE_CODE_SESSION_ID || '';
  const dir = join(env.CLAUDE_HOME || join(home, '.claude'), SERVED_DIR);
  if (!SESSION_ID.test(session) || ageMs(join(dir, WATCH_STAMP), now) === undefined || ageMs(join(dir, session), now) < MARK_HOLDS_MS) return '';
  const told = join(dir, `${TOLD_PREFIX}${session}`);
  if (ageMs(told, now) < TOLD_AGAIN_MS) return '';
  writeFileSync(told, '');
  return 'KIT GATES OFF in this session: the hook service does not hear from it, so no kit hook runs here: no call, commit, questionnaire or reply is checked, and no ruling is put before you. '
    + 'Tell the maintainer in your next reply, before anything else: exit this session and run `claude --resume`. Until then hold every standing rule by hand, start no agent that writes files, '
    + 'and if you are such an agent, change nothing and report this to the agent that started you; the one agent that repairs the kit in its own folder goes on (KIT-D247). This is said once a day.';
}

export function tellUnserved() {
  try {
    const notice = unservedNotice();
    if (notice) process.stderr.write(`${notice}\n`);
  } catch {
    /* the command itself still runs */
  }
}
