// shell-cwd.mjs — the directory a Bash/PowerShell command line acts in (KIT-T700). The harness resets a
// subagent's shell to its primary directory, so agents `cd /d/dev/repo && …`; a gate that resolves the
// repo from the hook's own cwd then sees no repo and no-ops. Following the command's `cd` segments names
// the repo the command really touches.
//
//   commandCwd(command, start?, { upto?, shell? }) -> the directory after every `cd <dir>` segment naming an existing
//     directory; `start` when none. With `upto` (a segment index of segments(command, { shell })) only the segments
//     before it count: the directory a hit in that segment runs in, not where the whole command ends.
//   failedCd(command, index, { start?, shell? }) -> the directory of an earlier `cd` that cannot succeed (it does not exist and
//     no `mkdir` before it makes it) when only `&&` joins that cd to segment `index`, so the shell never reaches the segment
//     (KIT-T1794); '' when the segment runs.

import { statSync } from 'node:fs';
import { resolve } from 'node:path';
import { cdTarget, segments, shellArgs, toPath } from './shell-segments.mjs';

export const isDirectory = (path) => { try { return statSync(path).isDirectory(); } catch { return false; } };

const MKDIR = /^(?:mkdir|md)$/i;

// The directories a `mkdir [-p] dir...` segment makes, resolved against `cwd`; a later `cd` into one follows it before it exists.
function madeDirectories(text, cwd) {
  const [tool = '', ...args] = shellArgs(text);
  return MKDIR.test(tool) ? args.filter((a) => !a.startsWith('-')).map((a) => resolve(cwd, toPath(a))) : [];
}

// Where a shell tool call starts: the payload's `cwd` (the shell's directory) when it names a directory, else the hook's own
// cwd, which is the session project root and not the directory a subagent's shell sits in (KIT-T1347).
export const payloadStartDir = (p) => (typeof p?.cwd === 'string' && p.cwd && isDirectory(p.cwd) ? p.cwd : process.cwd());

/**
 * The directory a failed `cd` names when segment `index` never runs: an earlier `cd <dir>` whose directory does not exist and
 * no earlier `mkdir` makes, with only `&&` between it and the segment, so the shell stops at the cd. '' when the segment runs.
 */
export function failedCd(command, index, { start = process.cwd(), shell = '' } = {}) {
  let cwd = start;
  let failed = '';
  const made = new Set();
  const parts = segments(String(command || ''), { shell });
  for (let i = 0; i < index && i < parts.length; i++) {
    const text = parts[i].text.trim();
    madeDirectories(text, cwd).forEach((dir) => made.add(dir));
    if (failed && parts[i].after !== '&&') failed = '';
    const target = cdTarget(text);
    if (!target) continue;
    const next = resolve(cwd, target);
    if (isDirectory(next) || made.has(next)) cwd = next;
    else if (!failed) failed = next;
  }
  return failed && parts[index]?.after === '&&' ? failed : '';
}

export function commandCwd(command, start = process.cwd(), { upto = Infinity, shell = '' } = {}) {
  let cwd = start;
  let index = 0;
  const made = new Set();
  for (const { text } of segments(String(command || ''), { shell })) {
    if (index++ >= upto) break;
    madeDirectories(text.trim(), cwd).forEach((dir) => made.add(dir));
    const target = cdTarget(text.trim());
    if (!target) continue;
    const next = resolve(cwd, target);
    if (isDirectory(next) || made.has(next)) cwd = next;
  }
  return cwd;
}
