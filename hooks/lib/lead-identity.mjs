// lead-identity.mjs — whether the command word of a segment is the tool it names (KIT-T2130).
//
//   leadTrust(texts) -> (lead) => boolean
//     `texts` is every segment text of the command and of the commands that run it. A lead is the tool it names only when it is a bare
//     name (no slash or backslash), no function or alias of that name is defined anywhere in the texts, and PATH is neither assigned
//     nor exported in them; otherwise its segment is judged by all its words and is never authored.

const SEPARATOR = /[\\/]/;
const PATH_ASSIGNED = /(?:^|[^\w])PATH\s*\+?=/;
const PATH_EXPORTED = /\b(?:export|declare|typeset|readonly)\b[^;&|\n]*\bPATH\b/;
const escaped = (name) => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function shadowed(name, texts) {
  const word = escaped(name);
  const definition = new RegExp(String.raw`(?:^|[^\w.-])(?:function\s+${word}\b|${word}\s*\(\s*\))`);
  const alias = new RegExp(String.raw`\balias\b[^;&|\n]*(?:^|[\s-])${word}=`);
  return texts.some((text) => definition.test(text) || alias.test(text));
}

export function leadTrust(texts) {
  const pathChanged = texts.some((text) => PATH_ASSIGNED.test(text) || PATH_EXPORTED.test(text));
  return (lead) => !pathChanged && !SEPARATOR.test(lead) && !shadowed(lead, texts);
}
