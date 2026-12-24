// script-written-earlier.mjs — whether another part of the same command may write the shell script a segment runs (KIT-T2130).
// The scan reads a script as it is on disk before the command runs, so `cp evil.sh ok.sh && bash ok.sh` would run text it never saw.
// A script that any other segment touches, in any position (before, after, a loop body, a background `&`, a pipeline sibling, an outer
// command that runs this one), is refused as unreadable. Writing a script in one call and running it in another is the way round it;
// a heredoc that authors the script is a touch like any other.
//
//   writtenEarlier(script, ctx) -> boolean   true when another segment may write or touch the script
//   ancestry(ctx) -> [{ text, vars, cwd }]   every other segment of this command and of the commands that run it, for a nested scan
//
// A segment touches the script when one of its words, quotes removed (a dash word when it holds a path separator or the file name
// anywhere), is the script, shares its file name, holds the name, is a folder above it, is a variable or glob left open, or resolves
// through links (symlink, hard link) to the same file, whatever the segment's lead: no command is trusted to only read. A
// substitution in a segment must itself hold only segments that touch nothing. The segment that runs the script touches it only
// through its own output redirect, so a command that only runs the script is never refused. A `cd` into a literal directory that
// exists, among the cds that open the command, only moves the shell and touches nothing, though that folder holds the script; a
// cd anywhere else (a subshell, a branch, a pipe, behind another command) or into a variable or glob is judged like any segment.

import { resolve } from 'node:path';
import { expandVariables } from './shell-variables.mjs';
import { lex } from './shell-lexer.mjs';
import { commandCwd, isDirectory } from './shell-cwd.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { substitutionBodies } from './printer-substitutions.mjs';
import { segments, toPath } from './shell-segments.mjs';
import { aliasOf, scriptIdentity } from './script-alias.mjs';

const OPEN_PATH = /[$`*?[]/;
const PATH_SEPARATOR = /[\\/]/;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
// `cd <literal dir>`: a whole segment's text, and with the `&&`, `;` or newline after it the next opening cd of a command.
const LITERAL_CD = String.raw`cd[ \t]+(?:'([^'$\x60*?[]+)'|"([^"$\x60*?[\\]+)"|([^\s'"$\x60*?[<>|&;(){}\\-][^\s'"$\x60*?[<>|&;(){}\\]*))`;
const OPENING_CD = new RegExp(String.raw`\s*${LITERAL_CD}[ \t]*(?:&&|;(?!;)|\r?\n)`, 'y');
const CD_ALONE = new RegExp(String.raw`^\s*${LITERAL_CD}\s*$`);

const slashed = (path) => String(path).replace(/\\/g, '/');
const fileName = (path) => slashed(path).replace(/.*\//, '');
const isWord = (token) => token.kind === 'word';

function touches(word, script, identity, cwd) {
  const name = fileName(script);
  if (word.startsWith('-')) {
    const value = word.slice(word.indexOf('=') + 1 || word.length);
    return PATH_SEPARATOR.test(word) || word.includes(name) || OPEN_PATH.test(word) || (value !== '' && aliasOf(value, identity, cwd));
  }
  const w = slashed(word);
  return w === script || fileName(w) === name || w.includes(name) || OPEN_PATH.test(w) || aliasOf(w, identity, cwd);
}

/** The segment's own words: all of them, and the output redirect targets. */
function wordsOf(text, vars, shell) {
  const { tokens } = lex(expandVariables(text, vars, shell), { shell });
  const words = tokens.filter(isWord);
  const outputs = words.filter((token) => tokens[tokens.indexOf(token) - 1]?.kind === 'redirect' && tokens[tokens.indexOf(token) - 1].op.includes('>'));
  return { words, outputs, assignsOnly: assignsOnly(tokens) };
}

/** True when the segment only sets variables (`S=path`, `export S=path`): no command runs and no file opens, so it writes nothing. */
function assignsOnly(tokens) {
  const [first, ...rest] = tokens[0]?.kind === 'word' && tokens[0].value === 'export' ? tokens.slice(1) : tokens;
  const all = first ? [first, ...rest] : [];
  return all.length > 0 && all.every((token) => isWord(token) && ASSIGNMENT.test(token.value));
}

/** True when every command of every substitution in the segment touches nothing. */
function substitutionsInert(segment, world) {
  return substitutionBodies(segment.text).every((body) => {
    const inner = segments(body, { shell: world.ctx.shell });
    if (inner.ambiguous) return false;
    return [...inner].every((part, i) => !touched({ text: part.text, vars: segment.vars, cwd: commandCwd(body, segment.cwd, { upto: i, shell: world.ctx.shell }) }, world));
  });
}

function touched(segment, world) {
  const { text, vars, cwd, moves } = segment;
  if (moves) return false;
  const { script, identity, ctx } = world;
  if (RUNS_TEXT.test(text) && !substitutionsInert(segment, world)) return true;
  const { words, outputs, assignsOnly: sets } = wordsOf(text, vars, ctx.shell);
  if (sets) return false;
  return (segment.running ? outputs : words).some((token) => touches(token.value, script, identity, cwd));
}

/** How many of the command's first segments are a `cd` into a directory that exists, each resolved from the one before. */
function openingMoves(command, start) {
  const cd = new RegExp(OPENING_CD);
  let cwd = start || process.cwd();
  let count = 0;
  for (let found = cd.exec(command); found; found = cd.exec(command)) {
    cwd = resolve(cwd, toPath(found.slice(1).find(Boolean)));
    if (!isDirectory(cwd)) break;
    count++;
  }
  return count;
}

/**
 * Every segment of the command, the outer commands' first: { text, vars, cwd, running, moves } (running: the one that runs the
 * script; moves: an opening `cd`).
 */
function allSegments(ctx) {
  const parts = ctx.parts || [];
  const at = ctx.at ?? 0;
  const moving = Math.min(at, openingMoves(String(ctx.raw || ''), ctx.startDir ?? ctx.cwd));
  const segment = (part, i) => ({ text: part.text, vars: ctx.vars, cwd: commandCwd(ctx.raw, ctx.startDir ?? ctx.cwd, { upto: i, shell: ctx.shell }), running: i === at, moves: i < moving && CD_ALONE.test(part.text) });
  const outer = (ctx.ancestors || []).map((found) => ({ ...found, running: false }));
  return [...outer, ...parts.map(segment)];
}

/** The segments a nested scan treats as outer: the one that runs the script keeps its words, minus the substitutions it holds. */
export function ancestry(ctx) {
  const bare = (text) => substitutionBodies(text).reduce((rest, body) => rest.replace(body, ''), text);
  return allSegments(ctx).map(({ text, vars, cwd, running, moves }) => ({ text: running ? bare(text) : text, vars, cwd, moves }));
}

export function writtenEarlier(script, ctx) {
  const all = allSegments(ctx);
  const world = { script: slashed(script), identity: scriptIdentity(script, ctx.cwd), ctx };
  return all.some((segment) => touched(segment, world));
}
