// Names the writer of a `builds --run` / `--wait` typed without the writer export (KIT-D232): the build-wrap gate keeps
// one note a call under <runtime>/writer-notes/, and builds reads it.
//
//   namedWriter({ flag, value, env }) -> { writer }   '' outside an agent's shell and where no call of it was noted
//                                     -> { refused }  the note fails to match, or two writers sent the same call

import { readFileSync, readdirSync, renameSync } from 'node:fs';
import { join } from 'node:path';
import { hasSession, inSession } from '../../hooks/lib/subagent-transcript.mjs';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { runtimeRoot } from '../runtime-path.mjs';

const FOLDER = 'writer-notes';
const UNUSED = '.json';
const USED = '.used';

function readNotes(env) {
  const dir = join(runtimeRoot(env), FOLDER);
  let names = [];
  try { names = readdirSync(dir).sort(); } catch { return []; }
  return names.flatMap((name) => {
    try {
      const file = join(dir, name);
      const { writer, command } = JSON.parse(readFileSync(file, 'utf8'));
      return [{ file, writer, command, used: !name.endsWith(UNUSED), session: writer.split('|')[0] }];
    } catch { return []; }
  });
}

/** True when `command` hands `flag` exactly `value`: quoted, or as one bare word. */
export function sends(command, flag, value) {
  const literal = value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`${flag}(?:\\s+|=)(?:"${literal}"|'${literal}'|${literal}(?=[\\s;&|)]|$))`).test(command);
}

const refusal = (flag, why) => `builds ${flag}: ${why}, so no writer can be named. Resend with the \`export CLAUDE_KIT_BUILD_WRITER=…\` line of your start notice in front (KIT-D232).`;

const ID = /^[\w-]+$/;

/** '' for a writer a transcript shows (or outside an agent's shell), else why the name is refused (KIT-T2431). */
export function unknownWriter(writer, env = process.env) {
  if (!writer || (!env.CLAUDECODE && !env.CLAUDE_CODE_SESSION_ID)) return '';
  const [session, agent, ...rest] = writer.split('|');
  const options = env.CLAUDE_HOME ? { claudeHome: env.CLAUDE_HOME } : {};
  const shaped = agent !== undefined && !rest.length && ID.test(session) && (!agent || ID.test(agent));
  const known = shaped && (agent ? inSession({ id: agent }, session, options) : hasSession(session, options));
  return known ? '' : `builds --wait: "${writer}" is not a known writer (no transcript of that session and agent), so no hold is opened for it. Resend without --writer, with the \`export CLAUDE_KIT_BUILD_WRITER=…\` line of your start notice in front (KIT-T2431).`;
}

export function namedWriter({ flag, value, env = process.env }) {
  if (env[WRITER_ENV]) return { writer: env[WRITER_ENV] };
  if (!env.CLAUDECODE && !env.CLAUDE_CODE_SESSION_ID) return { writer: '' };
  const notes = readNotes(env);
  const session = env.CLAUDE_CODE_SESSION_ID;
  const matching = notes.filter((note) => !note.used && sends(note.command, flag, value));
  const mine = matching.filter((note) => note.session === session);
  const writers = [...new Set(mine.map((note) => note.writer))];
  if (writers.length === 1) {
    // Kept as used: a second run of this call must not pass for a run nobody noted.
    try { renameSync(mine[0].file, `${mine[0].file}${USED}`); } catch { return { refused: refusal(flag, 'its note was taken by another run') }; }
    return { writer: writers[0] };
  }
  if (writers.length > 1) return { refused: refusal(flag, 'two writers sent this same call') };
  if (matching.length || notes.some((note) => note.session === session)) return { refused: refusal(flag, 'no note of this call matches what builds was given') };
  return { writer: '' };
}
