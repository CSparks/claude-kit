// inert-argument-functions.mjs — the shell functions a command defines whose arguments are only data (KIT-T1813).
//
//   inertArgumentFunctions(text) -> Set<string>
//     the names of the functions `text` defines (`name() { ... }`, `function name { ... }`) whose body never runs an argument:
//     no `"$@"`, `$*`, `eval`, `sh -c`, `xargs` or `$args`, and no command that is itself a `$` expansion. A call such as
//     `run copy "tests/x.cpp"` gives such a function a label and a name; neither is a command.
//   isFunctionCall(words, text, names) -> boolean
//     true when the segment's command word (past env assignments and control words) is a name in `names` and the segment
//     is a call, not another definition of it.

import { blindSegments } from './shell-segments.mjs';

const DEFINITION = /(?:^|[;&|{}()\n])\s*(?:function\s+([A-Za-z_][\w:.-]*)\s*(?:\(\s*\))?|([A-Za-z_][\w:.-]*)\s*\(\s*\))\s*\{/g;
const FORWARDS = /\$@|\$\*|\$\{[@*]|\beval\b|\b(?:ba|z|da|k)?sh\s+-\w*c\b|\bxargs\b|\$args\b|@args\b|\biex\b|invoke-expression/i;
const EXPANSION_LEAD = /^(?:(?:[A-Za-z_]\w*=\S*|do|then|else|elif|while|until|if|!|time|command|exec|env|\{|\()\s+)*["']?\$/i;
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const CONTROL_WORD = /^(?:do|then|else|elif|while|until|if|!)$/;
const DEFINES_ITSELF = /^\s*\(|^\s*\{/;

function bodyFrom(text, start) {
  let depth = 1;
  for (let i = start; i < text.length; i++) {
    if (text[i] === '{') depth++;
    else if (text[i] === '}' && --depth === 0) return text.slice(start, i);
  }
  return text.slice(start);
}

const runsAnArgument = (body) => FORWARDS.test(body) || blindSegments(body).some((seg) => EXPANSION_LEAD.test(seg.text.trim()));

export function inertArgumentFunctions(text) {
  const names = new Set();
  const source = String(text || '');
  for (const m of source.matchAll(DEFINITION)) {
    const name = m[1] || m[2];
    const body = bodyFrom(source, m.index + m[0].length);
    if (runsAnArgument(body)) names.delete(name);
    else names.add(name);
  }
  return names;
}

export function isFunctionCall(words, text, names) {
  if (!names || !names.size) return false;
  let at = 0;
  while (at < words.length && (ENV_ASSIGN.test(words[at].w) || CONTROL_WORD.test(words[at].w))) at++;
  const lead = words[at];
  return Boolean(lead) && names.has(lead.w) && !DEFINES_ITSELF.test(text.slice(lead.at + lead.w.length));
}
