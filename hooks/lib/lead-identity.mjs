// lead-identity.mjs — whether the command word of a segment is the tool it names (KIT-T2130).
//
//   leadTrust(texts) -> (lead) => boolean
//     `texts` is every segment text of the command and of the commands that run it. A lead is the tool it names only when it is a bare
//     name (no slash or backslash) and no text holds anything that can redefine a command or the search path: `alias`, `unalias`,
//     `hash`, `enable`, the `function` keyword, a `name()` definition, or the word PATH in any case. Otherwise the segment is judged
//     by all its words.

const SEPARATOR = /[\\/]/;
const REDEFINES = /\b(?:alias|unalias|hash|enable|function|path)\b|[\w.:[-]+\s*\(\s*\)/i;

export function leadTrust(texts) {
  const redefinable = texts.some((text) => REDEFINES.test(text));
  return (lead) => !redefinable && !SEPARATOR.test(lead);
}
