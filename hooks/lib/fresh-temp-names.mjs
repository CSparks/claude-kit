// fresh-temp-names.mjs — the variables a command binds to a file or folder it creates itself with `mktemp` (KIT-T2127).
//   freshTempNames(parts, upto) -> Set of names bound by `tmp=$(mktemp ...)` (or backticks) in a segment before `upto`: the only
//     assignment of the name, no `-u` or `--dry-run`, no `eval`, no form that could rebind it (`read`, `for`, `declare`, `export` ...)
//   isFreshOperand(operand, names) -> true for exactly `$name` or `${name}`, quoted or not
// `rm "$tmp"` removes what the command made, never a file already there; `$tmp/x`, `$tmp/*` and other variables stay unresolved.

const BINDING = /^\s*(?<name>[A-Za-z_]\w*)=("?)(?:\$\(\s*mktemp\b(?<paren>[^)]*)\)|`\s*mktemp\b(?<tick>[^`]*)`)\2\s*$/;
const DRY_RUN = /(?:^|\s)(?:-[A-Za-z]*u[A-Za-z]*|--dry-run)(?=\s|$)/;
const EVAL = /(?:^|[\s;&|(])eval\b/;
const REBINDERS = String.raw`(?:declare|typeset|local|readonly|export|read|mapfile|readarray|getopts|unset|for|printf\s+-v)`;
const VARIABLE = /^\$(?:\{(\w+)\}|(\w+))$/;

const escaped = (name) => name.replace(/[$()*+.?[\]\\^{|}]/g, '\\$&');

function boundOnce(name, text) {
  const assigned = text.match(new RegExp(String.raw`(?:^|[\s;&|(])${escaped(name)}=`, 'g')) || [];
  const rebound = new RegExp(String.raw`\b${REBINDERS}\b[^;\n&|]*\b${escaped(name)}\b`).test(text);
  return assigned.length === 1 && !rebound;
}

export function freshTempNames(parts, upto) {
  const texts = [...parts].map((part) => part.text);
  const whole = texts.join('\n');
  if (EVAL.test(whole)) return new Set();
  const names = new Set();
  for (const text of texts.slice(0, upto)) {
    const bound = BINDING.exec(text);
    if (!bound || DRY_RUN.test(bound.groups.paren ?? bound.groups.tick ?? '')) continue;
    if (boundOnce(bound.groups.name, whole)) names.add(bound.groups.name);
  }
  return names;
}

export function isFreshOperand(operand, names) {
  const named = VARIABLE.exec(String(operand).replace(/^["']|["']$/g, ''));
  return Boolean(named) && names.has(named[1] ?? named[2]);
}
