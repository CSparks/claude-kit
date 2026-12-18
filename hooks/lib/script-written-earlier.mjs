// script-written-earlier.mjs — whether another part of the same command may write the shell script a segment runs (KIT-T2130).
// The scan reads a script as it is on disk before the command runs, so `cp evil.sh ok.sh && bash ok.sh` would run text it never saw.
// A script that any other segment touches, in any position (before, after, a loop body, a background `&`, a pipeline sibling, an outer
// command that runs this one), is refused as unreadable.
//
//   writtenEarlier(script, ctx) -> '' | 'authored' | 'may-write'
//   ancestry(ctx) -> [{ text, vars, cwd }]   every other segment of this command and of the commands that run it, for a nested scan
//
// A segment touches the script when one of its words (a dash word when it holds a path separator or the file name anywhere) is the
// script, shares its file name, holds the name, is a folder above it, is a variable or glob left open, or resolves through links
// (symlink, hard link) to the same file. A segment whose lead is a trusted bare tool (lead-identity.mjs) that only reads touches it
// through an output redirect alone; a substitution in a segment must itself hold only segments that touch nothing. The segment that
// runs the script touches it only through its own output redirect. The one exemption: exactly `cat > script` or `tee script` fed by
// one real heredoc whose target is that script, before the run and joined to it by `;`, a newline or `&&` ('authored': the
// written-script scan reads that body); no other touch counts with it.

import { expandVariables } from './shell-variables.mjs';
import { lex } from './shell-lexer.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { substitutionBodies } from './printer-substitutions.mjs';
import { segments } from './shell-segments.mjs';
import { leadTrust } from './lead-identity.mjs';
import { aliasOf, realPath, sameRealPath, scriptIdentity } from './script-alias.mjs';

const HARMLESS_LEAD = /^(?:cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|\[|md5sum|sha\d*sum|cd|pushd|popd|mkdir|true|false|pwd|export|set|shift|exit|return|:|dirname|basename|readlink|realpath|date|uname|whoami|hostname|id|which|nproc)$/i;
const HEREDOC_WRITER = /^(?:cat|tee)$/i;
const CAT = /^cat$/i;
const HEREDOC_OPS = new Set(['<<', '<<-']);
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const CONTROL_WORD = /^(?:do|then|else|elif|if|while|until|!|\{)$/;
const OPEN_PATH = /[$`*?[]/;
const PATH_SEPARATOR = /[\\/]/;
const BODY_EXPANDS = /[$`]/;
const JOINS_RUN = new Set([';', '&&']);
const AUTHORED = 'authored';
const MAY_WRITE = 'may-write';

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

/** True when the segment is exactly `cat > script` or `tee script` fed by one real heredoc that writes that script. */
function authoredScript(tokens, lead, segment, identity, ctx, split) {
  const name = lead;
  const heredocs = tokens.filter((token) => token.kind === 'heredoc');
  if (!HEREDOC_WRITER.test(name) || !split || heredocs.length !== 1 || !HEREDOC_OPS.has(heredocs[0].op)) return false;
  const operands = tokens.filter((token) => isWord(token) && !token.redirect && !ASSIGNMENT.test(token.value)).slice(1).map((token) => token.value);
  const outs = tokens.filter((token) => token.kind === 'redirect');
  const cat = CAT.test(name);
  if (cat ? operands.length !== 0 || outs.length !== 1 || outs[0].op !== '>' : operands.length !== 1 || outs.length !== 0) return false;
  const target = cat ? tokens[tokens.indexOf(outs[0]) + 1]?.value : operands[0];
  const written = expandVariables(target || '', segment.vars, ctx.shell);
  if (!written || written.startsWith('-') || OPEN_PATH.test(written) || !sameRealPath(realPath(written, segment.cwd), identity.real)) return false;
  const found = split.heredocs.filter((heredoc) => heredoc.lead === lead && segment.text.includes(ctx.raw.slice(...heredoc.operator)));
  return found.length === 1 && found[0].targets.length === 1 && (found[0].quoted || !BODY_EXPANDS.test(found[0].body));
}

/** The segment's own words: all of them, and the output redirect targets. */
function wordsOf(text, vars, shell) {
  const { tokens } = lex(expandVariables(text, vars, shell), { shell });
  const words = tokens.filter(isWord);
  const outputs = words.filter((token) => tokens[tokens.indexOf(token) - 1]?.kind === 'redirect' && tokens[tokens.indexOf(token) - 1].op.includes('>'));
  return { tokens, words, outputs };
}

/** True when every command of every substitution in the segment touches nothing. */
function substitutionsInert(segment, world) {
  return substitutionBodies(segment.text).every((body) => {
    const inner = segments(body, { shell: world.ctx.shell });
    if (inner.ambiguous) return false;
    return [...inner].every((part, i) => classify({ text: part.text, vars: segment.vars, cwd: commandCwd(body, segment.cwd, { upto: i, shell: world.ctx.shell }), inherited: true }, world) === '');
  });
}

/** '' for a segment that touches nothing, 'authored' for the exempt heredoc form, else 'may-write'. */
function classify(segment, world) {
  const { text, vars, cwd } = segment;
  const { script, identity, ctx, split, trusted } = world;
  if (RUNS_TEXT.test(text) && !substitutionsInert(segment, world)) return MAY_WRITE;
  const { tokens, words, outputs } = wordsOf(text, vars, ctx.shell);
  const lead = words.find((token) => !token.redirect && !ASSIGNMENT.test(token.value) && !CONTROL_WORD.test(token.value))?.value;
  if (!lead) return '';
  const known = trusted(lead);
  const readsOnly = segment.running || (known && HARMLESS_LEAD.test(lead));
  if (!(readsOnly ? outputs : words).some((token) => touches(token.value, script, identity, cwd))) return '';
  return known && !segment.inherited && authoredScript(tokens, lead, segment, identity, ctx, split) ? AUTHORED : MAY_WRITE;
}

/** Every other segment of the command, the outer commands' first: { text, vars, cwd, inherited, running }. */
function otherSegments(ctx) {
  const parts = ctx.parts || [];
  const at = ctx.at ?? 0;
  const segment = (part, i) => ({ text: part.text, vars: ctx.vars, cwd: commandCwd(ctx.raw, ctx.startDir ?? ctx.cwd, { upto: i, shell: ctx.shell }), inherited: !(i < at && JOINS_RUN.has(parts[i + 1]?.after)), running: i === at });
  const outer = (ctx.ancestors || []).map((found) => ({ ...found, inherited: true, running: false }));
  return [...outer, ...parts.map(segment)];
}

/** The segments a nested scan treats as outer: the one that runs the script keeps its words, minus the substitutions it holds. */
export function ancestry(ctx) {
  const bare = (text) => substitutionBodies(text).reduce((rest, body) => rest.replace(body, ''), text);
  return otherSegments(ctx).map(({ text, vars, cwd, running }) => ({ text: running ? bare(text) : text, vars, cwd }));
}

export function writtenEarlier(script, ctx) {
  const all = otherSegments(ctx);
  const world = { script: slashed(script), identity: scriptIdentity(script, ctx.cwd), ctx, split: splitHeredocs(ctx.raw, { shell: ctx.shell }), trusted: leadTrust(all.map((segment) => segment.text)) };
  const found = all.map((segment) => classify(segment, world));
  if (found.includes(MAY_WRITE) || found.filter((kind) => kind === AUTHORED).length > 1) return MAY_WRITE;
  return found.includes(AUTHORED) ? AUTHORED : '';
}
