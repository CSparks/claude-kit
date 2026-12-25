// loop-search.mjs — a search whose file operand is a shell loop variable ranged over a glob or a file list (KIT-T1723):
//   for f in agents/*.md; do grep -c x "$f"; done        ls crates/*/src/*.rs | while read f; do grep -n fn "$f"; done
// The loop is a tree search by another route (one grep per file), so the retrieval gate refuses it with q code over the
// directory or the Grep tool with a glob. A loop over other values (`for n in 1 2 3`) and a loop filtering a command's own
// output stay allowed.
//
//   loopFileVariable(text, feedText) -> { name, list } | null       `for NAME in <list>` or `while read NAME` (the gate sees `read NAME`
//                                                                   once the keyword is cut) fed by the lister `feedText`, when the
//                                                                   list names files (a glob, a path, a file extension, ls/find)
//   loopedSearch(tool, argv, loops)      -> { name, list } | null   the loop whose variable is an operand of this search
//   loopSearchMsg({ command, loop, pattern, q }) -> string          the block text, its USE: line first

import { fileOperands } from './store-search.mjs';
import { useTree } from '../../lib/agent-gate-guide.mjs';
import { quote } from './index-answerable.mjs';

const FOR_HEAD = /^for\s+([A-Za-z_]\w*)\s+in\s+(.+)$/s;
const WHILE_READ = /^(?:while\s+)?(?:IFS=\S*\s+)?read\s+(?:-\w+\s+)*([A-Za-z_]\w*)\s*$/;
const LISTER_WORD = /^(?:ls|dir|find|fd|tree|git|get-childitem|gci)$/i;
const LISTING = /(?:\$\(|`)\s*(?:ls|dir|find|fd|tree|git\s+ls-files|rg\s+--files)\b/;
const FILE_WORD = /[*?[\]{}]|[\\/]|\.[A-Za-z][A-Za-z0-9]{0,5}$/;
const GLOB_CHARS = /[*?[{]/;
const MSG_WIDTH = 120;
const unquote = (a) => a.replace(/^["']|["']$/g, '');
const trunc = (s) => (s.length > MSG_WIDTH ? `${s.slice(0, MSG_WIDTH - 3)}...` : s);

const namesFiles = (list) => LISTING.test(list) || list.split(/\s+/).map(unquote).some((w) => FILE_WORD.test(w));

export function loopFileVariable(text, previousText = '') {
  const body = String(text || '').trim();
  const forLoop = FOR_HEAD.exec(body);
  if (forLoop) return namesFiles(forLoop[2]) ? { name: forLoop[1], list: forLoop[2].trim() } : null;
  const reading = WHILE_READ.exec(body);
  const lister = String(previousText || '').trim().split(/\s+/);
  if (reading && LISTER_WORD.test(lister[0].replace(/.*[\\/]/, '')) && namesFiles(lister.join(' '))) return { name: reading[1], list: lister.join(' ') };
  return null;
}

const isVariable = (operand, name) => new RegExp(`^\\$(?:${name}|\\{${name}\\})$`).test(unquote(operand));

export function loopedSearch(tool, argv, loops) {
  if (!loops.length) return null;
  const flags = argv.filter((a) => a.startsWith('-'));
  if (tool === 'sed' && (!flags.some((a) => /^-[A-Za-z]*n/.test(a)) || flags.some((a) => /^-[A-Za-z]*i|^--in-place/.test(a)))) return null;
  const operands = fileOperands(tool, argv);
  return loops.find(({ name }) => operands.some((o) => isVariable(o, name))) || null;
}

const scopeOf = (list) => {
  const word = list.split(/\s+/).map(unquote).find((w) => /[\\/]/.test(w) || GLOB_CHARS.test(w)) || '.';
  const head = word.slice(0, GLOB_CHARS.test(word) ? word.search(GLOB_CHARS) : word.length);
  const dir = head.includes('/') ? head.slice(0, head.lastIndexOf('/')) || '.' : '.';
  return { dir, glob: word.slice(word.lastIndexOf('/') + 1) };
};

export function loopSearchMsg({ command, loop, pattern, q }) {
  const { dir, glob } = scopeOf(loop.list);
  const text = pattern ? quote(pattern) : '<text>';
  const exact = `node "${q}" code ${text} --path ${dir}`;
  return [
    '',
    `BLOCKED: a search of every file a shell loop ranges over (for ${loop.name} in ${trunc(loop.list)}; the search names \$${loop.name}).`,
    `  ${trunc(command)}`,
    '',
    useTree(exact, q),
    `  or the Grep tool: pattern ${JSON.stringify(pattern || '<pattern>')}, path ${JSON.stringify(dir)}, glob ${JSON.stringify(glob)}, output_mode "content" ("count" for grep -c, "files_with_matches" for -l)`,
    '',
    'One call searches the whole set, ranked and compact; a per-file count is `q code <text> --path <dir> -c`.',
    'Still allowed: a loop over values that are no files (for n in 1 2 3), and a loop filtering a command\'s own output.',
    'If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).',
    '',
  ].join('\n');
}
