// shell-cwd.mjs — the directory a Bash/PowerShell command line acts in (KIT-T700). The harness resets a
// subagent's shell to its primary directory, so agents `cd /d/dev/repo && …`; a gate that resolves the
// repo from the hook's own cwd then sees no repo and no-ops. Following the command's `cd` segments names
// the repo the command really touches.
//
//   commandCwd(command, start?, { upto?, shell? }) -> the directory after every `cd <dir>` segment naming an existing
//     directory; `start` when none. With `upto` (a segment index of segments(command, { shell })) only the segments
//     before it count: the directory a hit in that segment runs in, not where the whole command ends.
//   failedCd(command, index, { shell? }) -> the directory of a first-step `cd` that is certain to fail (one literal absolute
//     word, no such directory) when only `&&` joins it to segment `index`, so the shell never reaches the segment (KIT-T1794);
//     '' whenever the segment may run.

import { statSync } from 'node:fs';
import { isAbsolute, resolve } from 'node:path';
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

// `cd` and exactly one fully literal word: a quoted string with no `$`, backtick, backslash or `!`, or a bare word with no
// shell-special character and no leading `-` or `~`. Anything else (a redirect, a comment, a second argument) is not matched.
const LITERAL_WORD = String.raw`(?:"[^"$\`\\!]*"|'[^']*'|[^\s"'$\`\\*?\[\]{}()<>|&;#!~-][^\s"'$\`\\*?\[\]{}()<>|&;#!]*)`;
const LITERAL_CD = new RegExp(String.raw`^cd\s+(${LITERAL_WORD})$`);

/**
 * The directory of a `cd` that is certain to fail when segment `index` is behind it, else ''. Certain means: the cd is the
 * command's first step, its target is one literal absolute word naming a directory that does not exist, and only `&&` joins
 * the steps from the cd to the segment, so the shell stops at the cd and never reaches the segment.
 */
export function failedCd(command, index, { shell = '' } = {}) {
  const parts = segments(String(command || ''), { shell });
  if (!(index >= 1 && index < parts.length) || parts.ambiguous) return '';
  const word = LITERAL_CD.exec(parts[0].text.trim())?.[1];
  if (!word) return '';
  const target = toPath(word);
  if (!isAbsolute(target) || isDirectory(target)) return '';
  return parts.slice(1, index + 1).every((part) => part.after === '&&') ? target : '';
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
