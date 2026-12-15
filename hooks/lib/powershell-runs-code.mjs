// Whether PowerShell text may run a command of its own: any `$(`, or a `(` outside quotes (a group, `@(...)`, a call).
// Quotes follow PowerShell: a backtick escapes outside single quotes, a backslash is a plain character, a single-quoted string is
// literal. Used to fail closed where the bash substitution reader (printer-substitutions.mjs) does not apply.
//
//   runsCode(text) -> boolean

const ESCAPE = '`';

export function runsCode(text) {
  const source = String(text);
  if (source.includes('$(')) return true;
  let quote = '';
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (ch === ESCAPE && quote !== "'") { i++; continue; }
    if (quote) { if (ch === quote) quote = ''; continue; }
    if (ch === '"' || ch === "'") quote = ch;
    else if (ch === '(') return true;
  }
  return false;
}
