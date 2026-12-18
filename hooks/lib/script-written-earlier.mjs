// script-written-earlier.mjs — whether an earlier segment of the same command may write the shell script a later segment runs
// (KIT-T2130). The scan reads a script as it is on disk before the command runs, so `cp evil.sh ok.sh && bash ok.sh` would run text it
// never saw. A script the command touches first is refused as unreadable.
//
//   writtenEarlier(script, ctx) -> '' | 'authored' | 'may-write'
//   ancestry(ctx) -> [{ text, vars, cwd }]   the segments before `ctx.at` and those of the commands that run this one, for a nested scan
//
// A segment before `ctx.at` touches the script when one of its words (an option's `=value` too) is the script, shares its file name,
// holds the name, is a folder above it, is a variable or glob left open, or resolves through links (symlink, hard link) to the same
// file. A segment led by a reader or a harmless builtin touches it only through an output redirect; a substitution in a segment
// (`$(`, backtick, `<(`, `>(`) must itself hold only segments that touch nothing. A touch is 'may-write' unless it is exactly
// `cat > script` or `tee script` fed by one real heredoc whose target is that script ('authored': the written-script scan reads that
// body). A nested script is never authored: the segments of every outer command count as earlier.

import { expandVariables } from './shell-variables.mjs';
import { lex } from './shell-lexer.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { substitutionBodies } from './printer-substitutions.mjs';
import { segments } from './shell-segments.mjs';
import { aliasOf, realPath, sameRealPath, scriptIdentity } from './script-alias.mjs';

const HARMLESS_LEAD = /^(?:cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|\[|md5sum|sha\d*sum|cd|pushd|popd|mkdir|true|false|pwd|export|set|shift|exit|return|:|dirname|basename|readlink|realpath|date|uname|whoami|hostname|id|which|nproc)$/i;
const HEREDOC_WRITER = /^(?:cat|tee)$/i;
const CAT = /^cat$/i;
const HEREDOC_OPS = new Set(['<<', '<<-']);
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const OPEN_PATH = /[$`*?[]/;
const BODY_EXPANDS = /[$`]/;
const AUTHORED = 'authored';
const MAY_WRITE = 'may-write';

const slashed = (path) => String(path).replace(/\\/g, '/');
const fileName = (path) => slashed(path).replace(/.*\//, '');
const pathPart = (word) => (word.startsWith('-') ? word.slice(word.indexOf('=') + 1 || word.length) : word);
const isWord = (token) => token.kind === 'word';

function touches(word, script, identity, cwd) {
  const w = slashed(pathPart(word));
  if (!w) return false;
  return w === script || fileName(w) === fileName(script) || w.includes(fileName(script)) || OPEN_PATH.test(w) || aliasOf(w, identity, cwd);
}

/** True when the segment is exactly `cat > script` or `tee script` fed by one real heredoc that writes that script. */
function authoredScript(tokens, lead, segment, identity, ctx, split) {
  const name = fileName(lead);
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
function substitutionsInert(segment, script, identity, ctx) {
  return substitutionBodies(segment.text).every((body) => {
    const inner = segments(body, { shell: ctx.shell });
    if (inner.ambiguous) return false;
    return [...inner].every((part, i) => classify({ text: part.text, vars: segment.vars, cwd: commandCwd(body, segment.cwd, { upto: i, shell: ctx.shell }), inherited: true }, script, identity, ctx, null) === '');
  });
}

function classify(segment, script, identity, ctx, split) {
  const { text, vars, cwd } = segment;
  if (RUNS_TEXT.test(text) && !substitutionsInert(segment, script, identity, ctx)) return MAY_WRITE;
  const { tokens, words, outputs } = wordsOf(text, vars, ctx.shell);
  const lead = words.find((token) => !token.redirect && !ASSIGNMENT.test(token.value))?.value;
  if (!lead) return '';
  const checked = HARMLESS_LEAD.test(fileName(lead)) ? outputs : words;
  if (!checked.some((token) => touches(token.value, script, identity, cwd))) return '';
  return !segment.inherited && authoredScript(tokens, lead, segment, identity, ctx, split) ? AUTHORED : MAY_WRITE;
}

/** The segments before this one, the outer commands' first: each { text, vars, cwd, inherited }. */
function earlierSegments(ctx) {
  const outer = (ctx.ancestors || []).map((segment) => ({ ...segment, inherited: true }));
  const own = (ctx.parts || []).slice(0, ctx.at ?? 0).map((part, i) => ({ text: part.text, vars: ctx.vars, cwd: commandCwd(ctx.raw, ctx.startDir ?? ctx.cwd, { upto: i, shell: ctx.shell }), inherited: false }));
  return [...outer, ...own];
}

export const ancestry = (ctx) => earlierSegments(ctx).map(({ text, vars, cwd }) => ({ text, vars, cwd }));

export function writtenEarlier(script, ctx) {
  const earlier = earlierSegments(ctx);
  if (!earlier.length) return '';
  const identity = scriptIdentity(script, ctx.cwd);
  const split = splitHeredocs(ctx.raw, { shell: ctx.shell });
  const found = earlier.map((segment) => classify(segment, slashed(script), identity, ctx, split));
  if (found.includes(MAY_WRITE) || found.filter((kind) => kind === AUTHORED).length > 1) return MAY_WRITE;
  return found.includes(AUTHORED) ? AUTHORED : '';
}
