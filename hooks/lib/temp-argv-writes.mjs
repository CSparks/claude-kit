// temp-argv-writes — proves that a `node -e` program writing through `process.argv[N]` writes into a folder the same command
// made with `mktemp -d` (KIT-T2207). Anything outside the one shape below is left unproven.
//
//   tempArgvProven(command, codeToken) -> the program with each proven argument read replaced by a literal name, or null
//
// The command is a `&&` chain that opens with `name=$(mktemp -d)` (lower-case name, no template or flag), runs only programs
// that cannot rebind a shell variable, expands nothing but that name, and holds one `node -e '<code>' args`. The code loads
// only fs, and names `process` only as the path of a whole-file read or write, or to exit or print: argv cannot change.

import { lex } from './shell-lexer.mjs';

const ASSIGNMENT = /^([a-z_]\w*)=("?)\$\(mktemp -d\)\2$/;
const SUBSTITUTION_BOUNDS = new Set(['open', 'close']);
const HARMLESS_LEADS = new Set(['node', 'curl', 'cygpath', 'head', 'tail', 'cat', 'wc', 'ls', 'echo', 'mkdir', 'stat']);
const SINGLE_QUOTED = /^'[^']*'$/;
const EXPANSION = /[$`]/;
const CHAIN = '&&';
const PLACEHOLDER = '"mktemp-file"';
const PATH_CALL = /\b(readFileSync|writeFileSync|appendFileSync)\(\s*process\.argv\[(\d+)\](?=\s*[,)])/g;
const PROCESS_CALL = /\bprocess\.(?:exit|stdout\.write)\(/g;
const FS_LOAD = /\brequire\(\s*(["'])(?:node:)?fs\1\s*\)/g;
const REACHES_ARGV = /\b(?:process|argv|require|import|eval|Function|constructor|globalThis|global|this|Reflect|module|with)\b|\\u/;

/** The token runs between operators, or null unless every operator is `&&` and no heredoc or comment stands in the line. */
function chain(tokens) {
  const parts = [[]];
  for (const token of tokens) {
    if (token.kind === 'heredoc' || token.kind === 'comment') return null;
    if (token.kind !== 'op') parts.at(-1).push(token);
    else if (token.op === CHAIN) parts.push([]);
    else return null;
  }
  return parts;
}

/** The variable the first part binds to a fresh temp folder, or ''. */
function boundName([word, ...bounds], marks) {
  if (!word || bounds.some((token) => !SUBSTITUTION_BOUNDS.has(token.kind))) return '';
  if (marks.some((mark) => mark.at < word.start || mark.at >= word.end)) return '';
  return ASSIGNMENT.exec(word.raw)?.[1] ?? '';
}

/** True when a later part is one harmless program whose words expand only `name`. */
function harmless(part, name) {
  const own = new RegExp(String.raw`\$${name}(?!\w)|\$\{${name}\}`, 'g');
  return HARMLESS_LEADS.has(part[0]?.raw) && part.every((token) => (token.kind === 'redirect' || token.kind === 'word')
    && (SINGLE_QUOTED.test(token.raw ?? '') || !EXPANSION.test((token.raw ?? '').replace(own, ''))));
}

const insideTemp = (raw, name) => new RegExp(String.raw`^"(?:\$${name}|\$\{${name}\})(?:/(?!\.\.?(?:/|"))[\w.-]+)+"$`).test(raw);

export function tempArgvProven(command, codeToken) {
  const { tokens, marks } = lex(String(command).trim(), { shell: 'bash' });
  const [first, ...later] = chain(tokens) ?? [[]];
  const name = boundName(first, marks);
  if (!name || !later.every((part) => harmless(part, name))) return null;
  const nodes = later.filter((part) => part[0].raw === 'node');
  if (nodes.length !== 1) return null;
  const [, flag, code, ...args] = nodes[0].filter((token) => token.kind === 'word' && !token.redirect);
  if (flag?.raw !== '-e' || code?.raw !== codeToken.raw || !SINGLE_QUOTED.test(code.raw)) return null;
  if (args.some((arg) => arg.value.startsWith('-'))) return null;
  let proven = true;
  // A read is held to the folder too: the program may give a write function a read function's name.
  const read = code.value.replace(PATH_CALL, (call, method, index) => {
    const arg = args[Number(index) - 1];
    if (!(arg && insideTemp(arg.raw, name))) proven = false;
    return `${method}(${PLACEHOLDER}`;
  });
  const rest = read.replace(FS_LOAD, ' ').replace(PROCESS_CALL, ' ');
  return proven && !REACHES_ARGV.test(rest) ? read : null;
}
