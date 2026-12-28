// What a cp, mv, Copy-Item or Move-Item call may write, read from the call's argument text under a STRICT allowlist.
//   copyTargets(tool, argText) -> { proven: { sources, destination, landings, under, recursive } | null, writes: string[] }
//     (cp and mv words bash brace-expands, `src/{a,b}.rs`, are expanded first: expandBraces)
//
// `proven` is set only for the shapes whose destination is known without running the shell:
//   - the tool is cp, mv, Copy-Item or Move-Item;
//   - every token is a plain literal: no glob, variable, substitution, brace, parenthesis, comment, unquoted
//     backslash (bash tools), backtick or comma (PowerShell tools), non-ASCII character, leading tilde or
//     unterminated quote; one exception: a cp source that is a glob after a literal start (`agents/*.md`), never the last
//     operand nor a -t value, lands at <directory>/<any name> (withGlobSources, KIT-T1890);
//   - the options are the small set that cannot change where bytes land (cp: -f -p -v -n -r -R, alone or clustered, and
//     their long forms with --recursive; mv: -f -v -n; Copy-Item/Move-Item: -Path -Destination -Force -Recurse, exact names),
//     plus `-t DIR` / `--target-directory DIR|=DIR` in their exact forms; a quoted token that starts with a dash is an
//     unknown option; cp `--parents` only with -t DIR and sources that stay under it: each lands at DIR/<its whole path>;
//   - one source and one destination, or several sources into a directory (the last operand, or -t DIR, or a lone
//     destination named with a trailing slash; cp and mv only); each source lands at DIR/<its name>.
// `landings[i]` is where `sources[i]` lands (the destination itself for a pair). `under` is where a source would land
// if the destination turns out to be a directory; a recursive copy adds `<landing>/any.rs` (and `<directory>/any.rs`
// for a copy into a directory), since anything may land beneath it. The caller must still show a landing resolves outside every adopted repo and is no existing directory.
//
// Everything else (any other option or cluster, -a, --parents without -t, links, a glob, an unquoted
// backslash, install, the `copy` alias) is uncertain: `writes` then lists every operand, every value glued to an
// option, and `<operand>/any.rs` (anything may land under a directory operand), so a gate judging them fails closed.
// A redirect (`> f`, `2>&1`, `< f`) is cut out of the tokens with its target; the caller judges redirects itself.
// `tokenize` and `isOption` are shared with touch-target.mjs. PowerShell parameters are read by powershell-parameter.mjs.

import './under-test.mjs';
import { parameterOf } from './powershell-parameter.mjs';
import { substitutionEnd } from './shell-substitutions.mjs';

const SAFE_SHORT = { cp: 'fpvnrR', mv: 'fvn' };
const SAFE_LONG = { cp: ['--force', '--preserve', '--verbose', '--no-clobber', '--recursive'], mv: ['--force', '--verbose', '--no-clobber'] };
const RECURSIVE_SHORT = /[rR]/;
const SHORT_CLUSTER = /^-([A-Za-z]+)$/;
const PAIR = 2;
const SEVERAL_OPERANDS = PAIR + 1;
const GNU_TOOL = /^(?:cp|mv)$/i;
const PS_TOOL = /^(?:copy-item|move-item)$/i;
const PS_RECURSE = 'recurse';
const PS_SWITCHES = ['force', PS_RECURSE];
const PS_VALUE_PARAMS = ['path', 'literalpath', 'destination'];
const REDIRECT_FD = /^(?:\d+|&)$/;
const ENDS_IN_SLASH = /[\\/]$/;
const NON_ASCII = '\\u0080-\\uffff';
const GNU_UNQUOTED_SPECIAL = new RegExp(`[*?[\\]{}()$\`\\\\!#${NON_ASCII}]`);
const PS_UNQUOTED_SPECIAL = new RegExp(`[*?[\\]{}()$\`,#@${NON_ASCII}]`);
const DOUBLE_QUOTED_SPECIAL = /[$`]|\\[$`"\\\n]/;
const OPTION_START = /^[-–—―]/;
const ANY_SOURCE_NAME = 'any.rs';
const GLOB_CHAR = /[*?[\]]/;
const GLOB_LEAD = /^[*?[\]]/;
const CP_TOOL = /^cp$/i;
const TARGET_OPTION = /^(?:-t|--target-directory(?:=.*)?)$/;
const PARENTS_OPTION = '--parents';

/** Tokens `{ v, quoted, impure, glob, other }` of `text` with redirects cut out (`glob`: an unquoted glob character made it
 * impure, `other`: anything else did); `open` when a quote never closes. A command substitution stays inside its word. */
export function tokenize(text, powershell) {
  const special = powershell ? PS_UNQUOTED_SPECIAL : GNU_UNQUOTED_SPECIAL;
  const out = [];
  let cur = null;
  let quote = '';
  let dropNext = false;
  const start = (quoted) => { cur = cur || { v: '', quoted, impure: false }; };
  const flush = () => {
    if (cur && dropNext) dropNext = false;
    else if (cur) out.push(cur);
    cur = null;
  };
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quote) {
      if (ch === quote) { quote = ''; continue; }
      cur.v += ch;
      if (quote === '"' && (DOUBLE_QUOTED_SPECIAL.test(ch + (text[i + 1] || '')) || (powershell && ch === '`'))) cur.impure = cur.other = true;
      continue;
    }
    if (ch === '"' || ch === "'") { start(true); quote = ch; continue; }
    if (/\s/.test(ch)) { flush(); continue; }
    const substitution = substitutionEnd(text, i, powershell);
    if (substitution > 0) { start(false); cur.v += text.slice(i, substitution); cur.impure = cur.other = true; i = substitution - 1; continue; }
    if (ch === '>' || ch === '<') {
      if (cur && !cur.quoted && REDIRECT_FD.test(cur.v)) cur = null; else flush();
      let j = i + 1;
      if (text[j] === ch) j++;
      const merge = text.slice(j).match(/^&(?:\d+|-)/);
      if (merge) j += merge[0].length; else dropNext = true;
      i = j - 1;
      continue;
    }
    start(false);
    cur.v += ch;
    if (special.test(ch) || (ch === '~' && cur.v === '~')) {
      cur.impure = true;
      if (GLOB_CHAR.test(ch)) cur.glob = true; else cur.other = true;
    }
  }
  const open = quote !== '';
  flush();
  return { tokens: out, open };
}

const stripSlash = (p) => String(p).replace(/[\\/]+$/, '');
const baseName = (p) => stripSlash(p).replace(/.*[\\/]/, '');
export const isOption = (t) => OPTION_START.test(t.v);
// A PowerShell option token read as a named parameter (the dash may be an en or em dash: PowerShell takes them all).
const parameterToken = (t) => parameterOf(`-${t.v.slice(1)}`);
const shapeOf = (source, destination) => ({ sources: [source], destination, landings: [destination], under: [`${stripSlash(destination)}/${baseName(source)}`], recursive: false });

// Sources copied into a directory: each lands at DIR/<its name>. A lone source named by -t has DIR/<name> as destination.
function directoryShape(sources, dir, nameOf = baseName) {
  const root = stripSlash(dir);
  const landings = sources.map((s) => `${root}/${nameOf(s)}`);
  return { sources, destination: sources.length === 1 ? landings[0] : root, landings, under: landings, recursive: false, directory: root };
}

// `cp --parents` writes each source under DIR at its whole relative path; a source that can leave DIR (absolute, drive-lettered,
// a `..` segment) has no provable landing.
const CLIMBS_OUT = /^(?:[\\/]|[A-Za-z]:|~)|(?:^|[\\/])\.\.(?:[\\/]|$)/;
const parentsName = (source) => String(source).replace(/\\/g, '/').replace(/^(?:\.\/)+/, '');

// A recursive copy writes anything beneath its landing path, so each landing is also judged as a directory; a copy into a
// directory that does not exist yet writes the copied tree straight into it, so the directory is judged too.
function recursiveShape(shape) {
  const places = [...shape.landings, ...shape.under, ...(shape.directory ? [shape.directory] : [])];
  const beneath = places.map((p) => `${p}/${ANY_SOURCE_NAME}`);
  return { ...shape, recursive: true, under: [...shape.under, ...beneath] };
}

// A cp source written as a glob (`agents/*.md`) names files whose names are unknown: each lands at <directory>/<any name>,
// and a pair's destination may be a file (one match) or a directory (several), so both are judged (KIT-T1890).
function withGlobSources(shape, globs) {
  if (!shape.sources.some((s) => globs.has(s))) return shape;
  const dir = shape.directory ?? stripSlash(shape.destination);
  const anywhere = `${dir}/${ANY_SOURCE_NAME}`;
  const landings = shape.sources.map((s, i) => (globs.has(s) ? anywhere : shape.landings[i]));
  return { ...shape, destination: shape.directory ? dir : shape.destination, landings, under: [...shape.under, anywhere], directory: dir };
}

function gnuProven(tool, tokens, globs = new Set()) {
  const name = tool.toLowerCase();
  const longs = SAFE_LONG[name];
  const positional = [];
  let dir = null;
  let recursive = false;
  let parents = false;
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (!isOption(t)) { positional.push(t.v); continue; }
    if (t.quoted) return null;
    if (t.v === PARENTS_OPTION && name === 'cp') { parents = true; continue; }
    const joined = t.v.startsWith('--target-directory=') ? t.v.slice('--target-directory='.length) : null;
    if (t.v === '-t' || t.v === '--target-directory' || joined !== null) {
      const value = joined ?? tokens[++i]?.v;
      if (!value || dir !== null || globs.has(value) || (joined === null && isOption(tokens[i]))) return null;
      dir = value;
    } else if (SHORT_CLUSTER.test(t.v)) {
      const letters = SHORT_CLUSTER.exec(t.v)[1];
      if (![...letters].every((c) => SAFE_SHORT[name].includes(c))) return null;
      recursive = recursive || RECURSIVE_SHORT.test(letters);
    } else if (longs.includes(t.v)) {
      recursive = recursive || t.v === '--recursive';
    } else return null;
  }
  if (parents) return parentsShape(positional, dir, globs, recursive);
  const plain = plainShape(positional, dir);
  const shape = plain && withGlobSources(plain, globs);
  return shape && recursive ? recursiveShape(shape) : shape;
}

// Only `-t DIR` proves a --parents copy: the directory is named, never guessed from the last operand.
function parentsShape(sources, dir, globs, recursive) {
  if (dir === null || !sources.length || sources.some((s) => globs.has(s) || CLIMBS_OUT.test(s))) return null;
  const shape = directoryShape(sources, dir, parentsName);
  return recursive ? recursiveShape(shape) : shape;
}

// -t DIR takes every operand as a source; otherwise the last of several operands is the directory, and two operands
// are a source and a destination that may be a file or a directory. A pair whose destination ends in a slash is a copy
// into that directory.
function plainShape(positional, dir) {
  if (dir !== null) return positional.length ? directoryShape(positional, dir) : null;
  if (positional.length >= SEVERAL_OPERANDS) return directoryShape(positional.slice(0, -1), positional.at(-1));
  if (positional.length !== PAIR) return null;
  return ENDS_IN_SLASH.test(positional[1]) ? directoryShape([positional[0]], positional[1]) : shapeOf(positional[0], positional[1]);
}

function psProven(tokens) {
  const positional = [];
  const named = {};
  let recursive = false;
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (!isOption(t)) { positional.push(t.v); continue; }
    if (t.quoted) return null;
    const parameter = parameterToken(t);
    if (!parameter) return null;
    const { name, value: glued } = parameter;
    if (PS_SWITCHES.includes(name) && glued === null) { recursive = recursive || name === PS_RECURSE; continue; }
    if (!PS_VALUE_PARAMS.includes(name) || named[name] !== undefined) return null;
    const value = glued ?? tokens[++i]?.v;
    if (!value) return null;
    named[name] = value;
  }
  if (named.path !== undefined && named.literalpath !== undefined) return null;
  const source = named.path ?? named.literalpath ?? positional.shift();
  const destination = named.destination ?? positional.shift();
  if (!source || !destination || positional.length || ENDS_IN_SLASH.test(destination)) return null;
  const shape = shapeOf(source, destination);
  return recursive ? recursiveShape(shape) : shape;
}

// An option may carry a path: after `=`, after `:` (PowerShell), or glued on (`-tDIR`, `-rtDIR`): every suffix of a short option.
function optionValues(option) {
  const values = option.includes('=') ? [option.slice(option.indexOf('=') + 1)] : [];
  if (option.startsWith('--')) return values;
  return [...values, ...Array.from({ length: Math.max(0, option.length - 2) }, (_, k) => option.slice(k + 2))];
}

// An operand holding command substitutions is judged by its literal text when every substitution is a plain command line
// (words and `+%-=:,` only) in the operand's last path component, where its output can only extend a file name: each is
// read as `x`. Any other substitution may name a directory, so the operand stands for a path no build directory excuses.
const SUBSTITUTION = /\$\([^()]*\)|`[^`]*`/g;
const PLAIN_COMMAND = /^[\w\s+%=:,-]*$/;
const SUBSTITUTION_MARK = /\$\(|`/;
const SUBSTITUTED_OPERAND = 'substituted-operand';
const LITERAL_NAME_PART = 'x';

function literalOperand(operand) {
  if (!SUBSTITUTION_MARK.test(operand)) return operand;
  const literal = operand.replace(SUBSTITUTION, (span, at) => {
    const body = span.startsWith('`') ? span.slice(1, -1) : span.slice(2, -1);
    return PLAIN_COMMAND.test(body) && !/[\\/]/.test(operand.slice(at + span.length)) ? LITERAL_NAME_PART : span;
  });
  return SUBSTITUTION_MARK.test(literal) ? SUBSTITUTED_OPERAND : literal;
}

// What an option token may carry as a path: PowerShell reads `-Name` or `-Name:value` (the value after the colon); a word that is no
// parameter stays whole. Elsewhere the POSIX rules apply (optionValues).
function optionOperands(t, powershell) {
  if (!powershell) return optionValues(t.v);
  const parameter = parameterToken(t);
  return parameter ? [parameter.value] : [t.v];
}

/** Every operand as a path a call might write, plus the names a directory operand could receive. */
function everyOperand(tokens, powershell) {
  const operands = tokens.flatMap((t) => (isOption(t) ? optionOperands(t, powershell) : [t.v])).filter(Boolean).map(literalOperand);
  return operands.flatMap((p) => [p, `${stripSlash(p)}/${ANY_SOURCE_NAME}`]);
}

// A word bash brace-expands: unquoted, every `{...}` group a comma list of plain path characters, no group nested (KIT-T1685).
const PLAIN = String.raw`[^\s'"{}$\`\\,]*`;
const BRACE_WORD = new RegExp(String.raw`^[^\s'"{}$\`\\]*(?:\{${PLAIN}(?:,${PLAIN})+\}[^\s'"{}$\`\\]*)+$`);
const FIRST_GROUP = /\{([^{}]*)\}/;

function expandWord(word) {
  const group = FIRST_GROUP.exec(word);
  if (!group) return [word];
  const [before, after] = [word.slice(0, group.index), word.slice(group.index + group[0].length)];
  return group[1].split(',').flatMap((alt) => expandWord(`${before}${alt}${after}`));
}

/**
 * The argument text with each brace word expanded as bash does (`src/{a,b}.rs` -> `src/a.rs src/b.rs`), so a copy written with
 * braces is judged by its real operands. Text holding a quote is left as is: its words cannot be split safely, and stays unproven.
 */
export function expandBraces(argText) {
  const text = String(argText);
  if (/['"]/.test(text)) return text;
  return text.split(/(\s+)/).map((word) => (BRACE_WORD.test(word) ? expandWord(word).join(' ') : word)).join('');
}

// The cp operands written as globs whose expansion cannot move the destination: only glob characters made them impure, they
// start with a literal (so no match can read as an option), and none is the last operand, which stays the destination
// (with -t the directory is its value, which gnuProven refuses as a glob).
function globSources(tool, tokens) {
  if (!CP_TOOL.test(tool)) return [];
  const targetOption = tokens.some((t) => TARGET_OPTION.test(t.v));
  const last = targetOption ? null : tokens.findLast((t) => !isOption(t));
  return tokens.filter((t) => t !== last && t.glob && !t.other && !t.quoted && !isOption(t) && !GLOB_LEAD.test(t.v));
}

export function copyTargets(tool, argText) {
  const powershell = PS_TOOL.test(tool);
  const { tokens, open } = tokenize(powershell ? String(argText) : expandBraces(argText), powershell);
  const globs = powershell ? [] : globSources(tool, tokens);
  const plain = !open && tokens.every((t) => !t.impure || globs.includes(t));
  const supported = powershell || GNU_TOOL.test(tool);
  const globNames = new Set(globs.map((t) => t.v));
  const proven = plain && supported ? (powershell ? psProven(tokens) : gnuProven(tool, tokens, globNames)) : null;
  return { proven, writes: proven ? [] : everyOperand(tokens, powershell) };
}
