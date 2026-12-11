// temp-variables.mjs — a write path that starts with the OS temp variable (KIT-T1905, KIT-T1906). `cat > $TEMP/tile.py` writes into
// the temp folder (the session scratchpad and the Claude temp folder live there), not to a file named `$TEMP` in the repo: the
// source-shell gate reads the folder the variable holds. The expansion fails closed: the path stays as written unless the shell
// that reads it spells the variable this way, the command names the variable only as the plain leading reference of a path, and
// nothing in it can have changed the variable.
//
//   expandTempVariable(path, { command, shell, env, tempDir }) -> path   the leading temp variable replaced by the folder it names;
//                                                                        else `path`
//     shell  'bash' reads `$TEMP` and `${TEMP}`; 'powershell' reads `$env:TEMP` and `${env:TEMP}`; 'cmd' reads `%TEMP%`;
//            any other value expands nothing
//     names  TEMP, TMP, TMPDIR

import { tmpdir } from 'node:os';

const NAMES = 'TEMP|TMP|TMPDIR';
const ENVIRONMENT_EDIT = /SetEnvironmentVariable|Set-Item|\bsetx\b/i;
// Code that builds a name or a command at run time can bind the variable without spelling it: eval, source, a leading dot-source,
// indirect expansion, a name reference, Invoke-Expression, iex, Set-Variable, New-Variable and their aliases. The first two count
// only where a command word may stand, so prose inside a script body does not.
const DYNAMIC = /(?:^|[;&|(){'"`\n]|\b(?:then|do|else|time|command|builtin|exec|sudo|xargs)\s)[ \t]*(?:eval|source)(?=\s|$)|(?:^|[;&|(\n])[ \t]*\.\s|\$\{!|\b(?:declare|typeset|local)\s+-\w*n\b|\bnameref\b|\b(?:Invoke-Expression|iex|Set-Variable|sv|New-Variable|nv)\b/i;
// Text after the leading reference that expands again (a variable, a substitution, a process substitution) leaves the folder unknown.
const EXPANSION = /[$`%]|[<>]\(/;

// Per shell: the spelling of a reference to NAME (`name` is the capture group), and whether names are case sensitive.
const SPELLINGS = {
  bash: { reference: (name) => `\\$\\{(${name})\\}|\\$(${name})`, flags: '' },
  powershell: { reference: (name) => `\\$env:(${name})|\\$\\{env:(${name})\\}`, flags: 'i' },
  cmd: { reference: (name) => `%(${name})%`, flags: 'i' },
};
const BEFORE_REFERENCE = '(?<![^\\s">])';
const AFTER_REFERENCE = '(?=[/\\\\"\\s;&|)]|$)(?![ \\t]*[-+*/]?=)';

const leading = (shell) => new RegExp(`^(?:${SPELLINGS[shell].reference(NAMES)})(?=[/\\\\]|$)`, SPELLINGS[shell].flags);
const plainReferences = (shell, name) => new RegExp(`${BEFORE_REFERENCE}(?:${SPELLINGS[shell].reference(name)})${AFTER_REFERENCE}`, `g${SPELLINGS[shell].flags}`);
const mentionsName = (text, name) => new RegExp(`(?<![A-Za-z0-9_])${name}(?![A-Za-z0-9_])`, 'i').test(text);

// True when the command names the variable any way but as a plain reference that opens a path: an assignment, a loop, `read`,
// `declare`, `Set-Variable`, a `${NAME:=x}` default, a quoted or escaped reference all leave the bare name behind.
const touchesVariable = (command, shell, name) => mentionsName(command.replace(plainReferences(shell, name), ' '), name);

export function expandTempVariable(path, { command = '', shell = '', env = process.env, tempDir = tmpdir() } = {}) {
  const text = String(path);
  if (!SPELLINGS[shell]) return text;
  const m = leading(shell).exec(text);
  if (!m || EXPANSION.test(text.slice(m[0].length))) return text;
  const name = m.slice(1).find(Boolean).toUpperCase();
  const source = String(command);
  if (touchesVariable(source, shell, name) || ENVIRONMENT_EDIT.test(source) || DYNAMIC.test(source)) return text;
  const folder = String(env[name] || env[name.toLowerCase()] || tempDir).replace(/\\/g, '/').replace(/\/+$/, '');
  return `${folder}${text.slice(m[0].length)}`;
}
