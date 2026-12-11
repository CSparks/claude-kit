// temp-variables.mjs — a write path that starts with the OS temp variable (KIT-T1905). `cat > $TEMP/tile.py` writes into the
// temp folder (the session scratchpad and the Claude temp folder live there), not to a file named `$TEMP` in the repo: the
// source-shell gate reads the folder the variable holds. A command that assigns or edits the variable itself is not
// resolved: the gate keeps judging the path as written.
//
//   expandTempVariable(path, { command, shell, env, tempDir }) -> path   the leading `$TEMP`, `${TMPDIR}`, `$env:TMP` or
//                                                                        `%TEMP%` replaced by the folder it names; else `path`

import { tmpdir } from 'node:os';

const NAMES = 'TEMP|TMP|TMPDIR';
const LEADING_VARIABLE = new RegExp(`^(?:\\$\\{(${NAMES})\\}|\\$(?:env:)?(${NAMES})|%(${NAMES})%)(?=[/\\\\]|$)`, 'i');
const ENVIRONMENT_EDIT = /SetEnvironmentVariable|Set-Item|\bsetx\b/i;

const mentionsAssignment = (command, name) => new RegExp(`(?<![\\w$])(?:env:)?${name}\\+?\\s*=`, 'i').test(command);

export function expandTempVariable(path, { command = '', env = process.env, tempDir = tmpdir() } = {}) {
  const text = String(path);
  const m = LEADING_VARIABLE.exec(text);
  if (!m) return text;
  const name = (m[1] || m[2] || m[3]).toUpperCase();
  if (mentionsAssignment(command, name) || ENVIRONMENT_EDIT.test(command)) return text;
  const folder = String(env[name] || env[name.toLowerCase()] || tempDir).replace(/\\/g, '/').replace(/\/+$/, '');
  return `${folder}${text.slice(m[0].length)}`;
}
