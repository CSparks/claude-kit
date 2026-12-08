// powershell-parameter — the one reading of a PowerShell named parameter (`-Path`, `-LiteralPath:x`, `-Confirm:$false`), shared by
// the delete and copy scans so a parameter is never read with the POSIX short-option rules (`-LiteralPath` is no `-L` glued to a path).
//
//   parameterOf(word)       -> { name (lower case), value } for a word that is a parameter, `value` the text after a colon or null; else null
//   isPathParameter(name)   -> true for -Path, -LiteralPath and their aliases: the parameter's value is a path

const PARAMETER = /^-([A-Za-z][\w-]*)(?::(.*))?$/;
const PATH_PARAMETERS = new Set(['path', 'literalpath', 'lp', 'pspath']);

export function parameterOf(word) {
  const found = PARAMETER.exec(String(word));
  return found ? { name: found[1].toLowerCase(), value: found[2] ?? null } : null;
}

export const isPathParameter = (name) => PATH_PARAMETERS.has(name);
