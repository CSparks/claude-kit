// fed-code-writes — code that echo or printf feeds into node, python or perl, judged for writes it may make to source
// (KIT-T2178). The path reader proves what a write touches; where it cannot, the line is refused.
//
//   fedWriteTrigger(command, { shell, isSource }) -> '' or why the fed code may write source
//       '' for a line with no pipe, or no interpreter that takes its program from stdin, for code with no write call, and
//       for node or python writes whose every path is a literal that is no source file. A `bash -c` or `sh -c` string is
//       judged the same way. PowerShell also feeds a bare quoted string.

import { commandWords, isPipe, segmentsOf } from './inert-spans.mjs';
import { lex } from './shell-lexer.mjs';
import { FS_WRITE } from './shell-write-scan.mjs';
import { writeCallTargets } from './shell-write-target.mjs';

const PRINTER = /^(?:echo|printf|write-output|write)$/i;
export const INTERPRETER = /^(?:node(?:js)?|python[\d.]*|pypy[\d.]*|py|perl)(?:\.exe)?$/i;
// A call by a method name the code puts together as it runs.
const JOINED_NAME = /\[\s*(?:['"`][\w$]*['"`]\s*\+|[A-Za-z_$][\w$]*\s*\+\s*['"`])[^\]]*\]\s*\(|getattr\s*\([^)]*\+/;
const SHELL = /^(?:bash|sh|zsh|dash)(?:\.exe)?$/i;
// Words that stand before a command word and run it.
const WRAPPER = /^(?:env|command|exec|nohup|nice|sudo|time|timeout|then|do|else|[{}(!]|\d+(?:\.\d+)?[smhd]?|-.*|[A-Za-z_]\w*=.*)$/;
// Per interpreter, the flags that bring its own program: what is piped in is then data. Any other flag is a plain one.
const OWN_PROGRAM = [
  [/^node/i, /^(?:-e|-p|-pe|--eval|--print)$/],
  [/^(?:py|pypy)/i, /^-[BIuOEsSqb]*[cm]$/],
  [/^perl/i, /^-[lnpaswW0-9]*[eE]$/],
];
const STDIN_NAME = /^\/dev\/stdin$/;
// Flags whose next word is their value, not a script.
const VALUE_FLAG = /^-(?:r|W|X|-require|-import|-loader)$/;
const QUOTED_START = /^["']/;
const EXPANDS = /\$|`/;
const ESCAPED = /\\./g;
const QUOTED_PARTS = /("(?:[^"\\]|\\.)*")|'[^']*'/g;
// Perl has no path reader here: a call that writes, runs a program or loads code refuses, and so does any open whose
// mode is not a literal read.
const PERL_WRITE = /\b(?:rename|unlink|copy|move|cp|mv|truncate|symlink|link|mkdir|rmdir|system|exec|qx|eval|do|require|use|rmtree|remove_tree|syswrite|sysopen)\b|::|->|`/;
const PERL_PRAGMA = /\buse\s+(?:strict|warnings|utf8)\s*;/g;
const GROUP_END = /^(?:\}|\)|done|fi|esac)$/;
// A whole perl program that only matches and prints: a pattern with no interpolation and no brace, so no code runs in
// it, under `print if`, `unless` or `&& print`. Arrows and colons inside such a pattern are text.
const PERL_MATCH_ONLY = /^\s*(?:(?:print|next|last)\s+)?(?:(?:if|unless)\s+)?!?\/(?:[^\/\\$@{\n]|\\.|\$(?=\/))*\/[imsxg]*\s*(?:(?:&&|and)\s*print\s*)?;?\s*$/;
const PERL_OPEN = /\bopen\b/g;
const PERL_READ_OPEN = /\bopen\s*\(?\s*(?:my\s+)?\$?\w+\s*,\s*(['"])<(?![+])[^'"|]*\1/g;
const PYTHON_OPEN = /\bopen\s*\(\s*(['"])([^'"\\]*)\1\s*,\s*(['"])[rbtU]*[wax+][bt+]*\3/g;
const COPY_OR_RENAME = /\b(?:cp|cpSync|copyFile|copyFileSync|rename|renameSync|symlink|symlinkSync|link|linkSync)\s*\(/;
const EXTENSION = /\.[A-Za-z0-9]+$/;
const MAX_SHELL_DEPTH = 3;

export const interpreterName = (token) => nameOf(token);
export const ownProgram = (name) => OWN_PROGRAM.find(([kind]) => kind.test(name))[1];
const nameOf = (token) => token.value.replace(/.*[\\/]/, '').replace(/^\(+|\)+$/g, '');
const count = (text, pattern) => (text.match(pattern) ?? []).length;

/** The segment's words from the first one that is no wrapper of the command after it. */
export function fromRunner(segment) {
  const words = commandWords(segment);
  const at = words.findIndex((token) => !WRAPPER.test(token.value));
  return at < 0 ? [] : words.slice(at);
}

// True when the segment runs an interpreter that takes its program from stdin: no flag brings a program and no script
// is named. After `-` or `/dev/stdin` every further word is an argument of the piped program.
export function readsProgram([lead, ...args]) {
  if (!lead || !INTERPRETER.test(nameOf(lead))) return false;
  const brings = ownProgram(nameOf(lead));
  for (let i = 0; i < args.length; i++) {
    const { value } = args[i];
    if (value === '-' || STDIN_NAME.test(value)) return true;
    if (brings.test(value)) return false;
    if (VALUE_FLAG.test(value)) i++;
    else if (value !== '}' && !value.startsWith('-')) return false;
  }
  return true;
}

// The words one segment prints: an echo's or printf's arguments, or PowerShell's bare string before a pipe.
function printedBy(segment, shell) {
  const [lead, ...args] = fromRunner(segment);
  if (!lead) return [];
  if (PRINTER.test(nameOf(lead))) return args;
  return shell === 'powershell' && isPipe(segment.after) && QUOTED_START.test(lead.raw ?? '') ? [lead, ...args] : [];
}

// The segments whose output can reach the interpreter at `index`: its pipeline, or everything before it when a group
// or a loop writes into the pipe. None when no pipe feeds it.
function upstream(segments, index) {
  const empty = (segment) => !commandWords(segment).length;
  let i = index;
  while (i > 0 && !isPipe(segments[i].before) && (segments[i].before?.kind === 'open' || empty(segments[i - 1]))) i--;
  const found = [];
  for (; i > 0 && isPipe(segments[i].before); i--) {
    const lead = commandWords(segments[i - 1])[0];
    if (!lead || GROUP_END.test(lead.value)) return segments.slice(0, index);
    found.unshift(segments[i - 1]);
  }
  return found;
}

// True when the shell may put a value into the word: a `$` or backtick that single quotes and escapes do not hold.
export const filledIn =(raw) => EXPANDS.test(raw.replace(QUOTED_PARTS, (_, double) => double ?? '').replace(ESCAPED, ''));

// Why `code`, fed to the interpreter named `interpreter`, may write source; `isSource` judges one path.
export function judged(code, interpreter, isSource) {
  if (/perl/i.test(interpreter)) {
    if (PERL_MATCH_ONLY.test(code)) return '';
    const unread = count(code, PERL_OPEN) > count(code, PERL_READ_OPEN);
    return unread || PERL_WRITE.test(code.replace(PERL_PRAGMA, ' ')) ? 'fed perl code may write, run a program or load code' : '';
  }
  const openTargets = [...code.matchAll(PYTHON_OPEN)].map((m) => m[2]);
  const rest = code.replace(PYTHON_OPEN, ' ');
  const targets = FS_WRITE.test(rest) ? writeCallTargets(rest) : [];
  if (!targets) return 'fed code writes through a path the check cannot read';
  if (COPY_OR_RENAME.test(rest) && targets.some((path) => !EXTENSION.test(path))) return 'fed code copies or renames onto a name that may be a folder';
  return [...openTargets, ...targets].some(isSource) ? 'fed code writes a source file' : '';
}

export function fedWriteTrigger(command, { shell = '', isSource } = {}, depth = 0) {
  const segments = segmentsOf(lex(String(command), { shell }).tokens);
  for (const segment of segments) {
    const [lead, ...args] = fromRunner(segment);
    if (!lead || !SHELL.test(nameOf(lead)) || depth >= MAX_SHELL_DEPTH) continue;
    const flag = args.findIndex((arg) => /^-\w*c$/.test(arg.value));
    const why = flag >= 0 && args[flag + 1] ? fedWriteTrigger(args[flag + 1].value, { shell: 'bash', isSource }, depth + 1) : '';
    if (why) return why;
  }
  for (const [index, segment] of segments.entries()) {
    const words = fromRunner(segment);
    if (!readsProgram(words)) continue;
    const printed = upstream(segments, index).flatMap((source) => printedBy(source, shell));
    if (!printed.length) continue;
    if (printed.some((arg) => filledIn(arg.raw ?? ''))) return 'fed code holds a value the shell fills in';
    const code = printed.map((arg) => arg.value).join(' ');
    if (JOINED_NAME.test(code)) return 'fed code calls a method whose name it joins as it runs';
    const why = judged(code, nameOf(words[0]), isSource);
    if (why) return why;
  }
  return '';
}
