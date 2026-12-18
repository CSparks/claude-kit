// script-written-earlier.mjs — whether another part of the same command may write the shell script a segment runs (KIT-T2130).
// The scan reads a script as it is on disk before the command runs, so `cp evil.sh ok.sh && bash ok.sh` would run text it never saw.
// A script that any other segment touches, in any position (before, after, a loop body, a background `&`, a pipeline sibling, an outer
// command that runs this one), is refused as unreadable. Writing a script in one call and running it in another is the way round it;
// a heredoc that authors the script is a touch like any other.
//
//   writtenEarlier(script, ctx) -> boolean   true when another segment may write or touch the script
//   ancestry(ctx) -> [{ text, vars, cwd }]   every other segment of this command and of the commands that run it, for a nested scan
//
// A segment touches the script when one of its words (a dash word when it holds a path separator or the file name anywhere) is the
// script, shares its file name, holds the name, is a folder above it, is a variable or glob left open, or resolves through links
// (symlink, hard link) to the same file. A segment whose lead is a trusted bare tool (lead-identity.mjs) that only reads touches it
// through an output redirect alone; a substitution in a segment must itself hold only segments that touch nothing. The segment that
// runs the script touches it only through its own output redirect.

import { expandVariables } from './shell-variables.mjs';
import { lex } from './shell-lexer.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { substitutionBodies } from './printer-substitutions.mjs';
import { segments } from './shell-segments.mjs';
import { leadTrust } from './lead-identity.mjs';
import { aliasOf, scriptIdentity } from './script-alias.mjs';

const HARMLESS_LEAD = /^(?:cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|\[|md5sum|sha\d*sum|cd|pushd|popd|mkdir|true|false|pwd|export|set|shift|exit|return|:|dirname|basename|readlink|realpath|date|uname|whoami|hostname|id|which|nproc)$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const CONTROL_WORD = /^(?:do|then|else|elif|if|while|until|!|\{)$/;
const OPEN_PATH = /[$`*?[]/;
const PATH_SEPARATOR = /[\\/]/;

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
  return { words, outputs };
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
  const { text, vars, cwd } = segment;
  const { script, identity, ctx, trusted } = world;
  if (RUNS_TEXT.test(text) && !substitutionsInert(segment, world)) return true;
  const { words, outputs } = wordsOf(text, vars, ctx.shell);
  const lead = words.find((token) => !token.redirect && !ASSIGNMENT.test(token.value) && !CONTROL_WORD.test(token.value))?.value;
  if (!lead) return false;
  const readsOnly = segment.running || (trusted(lead) && HARMLESS_LEAD.test(lead));
  return (readsOnly ? outputs : words).some((token) => touches(token.value, script, identity, cwd));
}

/** Every segment of the command, the outer commands' first: { text, vars, cwd, running } (running: the one that runs the script). */
function allSegments(ctx) {
  const parts = ctx.parts || [];
  const at = ctx.at ?? 0;
  const segment = (part, i) => ({ text: part.text, vars: ctx.vars, cwd: commandCwd(ctx.raw, ctx.startDir ?? ctx.cwd, { upto: i, shell: ctx.shell }), running: i === at });
  const outer = (ctx.ancestors || []).map((found) => ({ ...found, running: false }));
  return [...outer, ...parts.map(segment)];
}

/** The segments a nested scan treats as outer: the one that runs the script keeps its words, minus the substitutions it holds. */
export function ancestry(ctx) {
  const bare = (text) => substitutionBodies(text).reduce((rest, body) => rest.replace(body, ''), text);
  return allSegments(ctx).map(({ text, vars, cwd, running }) => ({ text: running ? bare(text) : text, vars, cwd }));
}

export function writtenEarlier(script, ctx) {
  const all = allSegments(ctx);
  const world = { script: slashed(script), identity: scriptIdentity(script, ctx.cwd), ctx, trusted: leadTrust(all.map((segment) => segment.text)) };
  return all.some((segment) => touched(segment, world));
}
