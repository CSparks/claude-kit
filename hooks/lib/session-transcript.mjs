// session-transcript — the transcript of the session a command runs in, for a dry run of the gates that read the turn
// (the newest user message, the calls made this turn). Claude Code keeps it at <claude home>/projects/<encoded cwd>/<session>.jsonl;
// the session that is running writes it, so the newest file of that folder is the live session's.
//
//   currentTranscript(dir, { claudeHome }) -> the newest transcript file for the session started in `dir` or in its git root,
//                                             or '' when none is found
//   sessionOf(file)                        -> the session id: the file's name without `.jsonl`

import { readdirSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, join } from 'node:path';
import { gitTry } from './exec.mjs';

const TRANSCRIPT = /\.jsonl$/;
const ENCODED_OUT = /[^A-Za-z0-9~_-]/g;

const claudeHomeDir = () => process.env.CLAUDE_HOME || join(homedir(), '.claude');

export const sessionOf = (file) => basename(file, '.jsonl');

function newestIn(folder) {
  let newest = { file: '', mtimeMs: -1 };
  try {
    for (const name of readdirSync(folder).filter((n) => TRANSCRIPT.test(n))) {
      const { mtimeMs } = statSync(join(folder, name));
      if (mtimeMs > newest.mtimeMs) newest = { file: join(folder, name), mtimeMs };
    }
  } catch { /* no such folder */ }
  return newest;
}

export function currentTranscript(dir, { claudeHome = claudeHomeDir() } = {}) {
  const top = gitTry(['rev-parse', '--show-toplevel'], dir);
  const starts = [...new Set([dir, top.ok ? top.out.trim() : ''].filter(Boolean))];
  const found = starts.map((start) => newestIn(join(claudeHome, 'projects', start.replace(ENCODED_OUT, '-'))));
  return found.sort((a, b) => b.mtimeMs - a.mtimeMs)[0]?.file || '';
}
