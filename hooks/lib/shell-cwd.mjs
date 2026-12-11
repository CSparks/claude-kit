// shell-cwd.mjs — the directory a Bash/PowerShell command line acts in (KIT-T700). The harness resets a
// subagent's shell to its primary directory, so agents `cd /d/dev/repo && …`; a gate that resolves the
// repo from the hook's own cwd then sees no repo and no-ops. Following the command's `cd` segments names
// the repo the command really touches.
//
//   commandCwd(command, start?, { upto?, shell? }) -> the directory after every `cd <dir>` segment naming an existing
//     directory; `start` when none. With `upto` (a segment index of segments(command, { shell })) only the segments
//     before it count: the directory a hit in that segment runs in, not where the whole command ends.
//   missingCd(command, index, { start?, shell? }) -> the first `cd` target before segment `index` that is no directory, for the
//     block message (KIT-T1794); '' when every cd names one.

import { statSync } from 'node:fs';
import { resolve } from 'node:path';
import { cdTarget, segments, shellArgs, toPath } from './shell-segments.mjs';
import { expandTempVariable } from './temp-variables.mjs';

export const isDirectory = (path) => { try { return statSync(path).isDirectory(); } catch { return false; } };

const MKDIR = /^(?:mkdir|md)$/i;

// The directory a `cd` segment names, its leading OS temp variable read the way a write's path is (temp-variables.mjs).
const cdDirectory = (text, command, shell) => {
  const target = cdTarget(text);
  return target ? expandTempVariable(target, { command, shell }) : '';
};

// The directories a `mkdir [-p] dir...` segment makes, resolved against `cwd`; a later `cd` into one follows it before it exists.
function madeDirectories(text, cwd) {
  const [tool = '', ...args] = shellArgs(text);
  return MKDIR.test(tool) ? args.filter((a) => !a.startsWith('-')).map((a) => resolve(cwd, toPath(a))) : [];
}

// Where a shell tool call starts: the payload's `cwd` (the shell's directory) when it names a directory, else the hook's own
// cwd, which is the session project root and not the directory a subagent's shell sits in (KIT-T1347).
export const payloadStartDir = (p) => (typeof p?.cwd === 'string' && p.cwd && isDirectory(p.cwd) ? p.cwd : process.cwd());

/**
 * The first `cd` target before segment `index` that names no directory (and no earlier `mkdir` makes), or ''. Only for a
 * block message: the write is judged where commandCwd puts it whether or not the cd would run.
 */
export function missingCd(command, index, { start = process.cwd(), shell = '' } = {}) {
  let cwd = start;
  const made = new Set();
  const parts = segments(String(command || ''), { shell });
  for (let i = 0; i < index && i < parts.length; i++) {
    const text = parts[i].text.trim();
    madeDirectories(text, cwd).forEach((dir) => made.add(dir));
    const target = cdDirectory(text, command, shell);
    if (!target) continue;
    const next = resolve(cwd, target);
    if (isDirectory(next) || made.has(next)) cwd = next;
    else return next;
  }
  return '';
}

export function commandCwd(command, start = process.cwd(), { upto = Infinity, shell = '' } = {}) {
  let cwd = start;
  let index = 0;
  const made = new Set();
  for (const { text } of segments(String(command || ''), { shell })) {
    if (index++ >= upto) break;
    madeDirectories(text.trim(), cwd).forEach((dir) => made.add(dir));
    const target = cdDirectory(text.trim(), command, shell);
    if (!target) continue;
    const next = resolve(cwd, target);
    if (isDirectory(next) || made.has(next)) cwd = next;
  }
  return cwd;
}
