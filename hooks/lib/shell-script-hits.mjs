// shell-script-hits.mjs — the writes a shell script file run by bash, sh, zsh, dash or ksh makes, judged from its body like a heredoc
// body (KIT-T2116, KIT-T2119).
//
//   SHELL_INTERPRETER                   the shells whose script argument is read
//   shellScriptHits(rest, ctx, scan, argText) -> hits of the script's body: `rest` the words after the shell word ({ w, at }), `ctx` the
//                                          scan context, `scan` scanAllShellWrites, `argText` the text after the shell word (a quoted
//                                          path with a space is one operand); [] for an inline `-c` string, a shell that reads
//                                          stdin, a committed script of an adopted repo (a later ruling) or no operands at all
//
// The script is the first operand after the options (shell-invocation.mjs). It is read from the temp dir, from any path outside every
// adopted repo, and from a script inside one that is untracked, changed since its commit or under a build-output folder (an agent can
// write those itself); only a committed, unchanged, tracked script stays unjudged. Closed by default: an ambiguous hit (the gate
// refuses) stands for arguments that name no script, a script path a variable or a substitution supplies, a script that cannot be
// read and a chain of scripts run more than MAX_SCRIPT_DEPTH deep.

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { unreadHit } from './code-fed-hits.mjs';
import { gitTry } from './exec.mjs';
import { adopted, gitRootOfFileChecked } from './paths.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { toPath } from './shell-segments.mjs';
import { shellInvocation } from './shell-invocation.mjs';
import { expandVariables } from './shell-variables.mjs';
import { ancestry, writtenEarlier } from './script-written-earlier.mjs';
import { pathOperands } from './quoted-operands.mjs';

export const SHELL_INTERPRETER = /^(?:bash|sh|zsh|dash|ksh)$/i;
const MAX_SCRIPT_DEPTH = 3;
const SPAN_LENGTH = 80;
const UNNAMEABLE = /[$`]/;
const BUILD_OUTPUT = /(?:^|\/)(?:node_modules|vendor|\.venv|venv|dist|build|target|out|obj|\.cache|tmp|temp)\//;

const unquoted = (word) => word.replace(/^["']|["']$/g, '');
const refuse = (ctx, reason, trigger) => [unreadHit(ctx.ambiguous, { reason, at: 0, span: trigger.slice(0, SPAN_LENGTH), trigger })];

const underTemp = (abs) => {
  const rel = relative(realpathSync.native(resolve(tmpdir())), abs);
  return !rel.startsWith('..') && !isAbsolute(rel);
};

/**
 * True for a script the repo's own history holds: HEAD has a blob at exactly that path (a literal pathspec, so a name with glob
 * characters matches no other file) and the file's content hashes to that blob, whatever the index flags (assume-unchanged and
 * skip-worktree hide an edit from `git status`). A script under a build-output folder is never committed work: an agent writes those.
 */
function committedScript(real, root) {
  const rel = relative(root, real).replace(/\\/g, '/');
  if (BUILD_OUTPUT.test(rel)) return false;
  const listed = gitTry(['ls-files', '-z', '--', `:(literal)${rel}`], root);
  if (!listed.ok || listed.out !== `${rel}\0`) return false;
  const committed = gitTry(['rev-parse', '--verify', '-q', `HEAD:${rel}`], root);
  const current = gitTry(['hash-object', '--', real], root);
  return committed.ok && current.ok && committed.out.trim() !== '' && committed.out.trim() === current.out.trim();
}

/** { body } of a script the scan may read, { skip } for a committed one in an adopted repo, { unread } for one it may read and cannot. */
function readScriptFile(path, ctx) {
  const injected = ctx.readScript(path);
  if (injected) return { body: injected };
  try {
    const abs = resolve(ctx.cwd || process.cwd(), toPath(path));
    const real = existsSync(abs) ? realpathSync.native(abs) : abs;
    const root = underTemp(real) ? '' : gitRootOfFileChecked(real);
    if (adopted(root) && committedScript(real, root)) return { skip: true };
    return { body: readFileSync(real, 'utf8') };
  } catch {
    return { unread: true };
  }
}

/** The script operand with the variables the command assigns as one literal expanded, read as the shell reads it (quoted or not). */
function scriptPath(script, argText, ctx) {
  if (!script.includes('$')) return script;
  if (!argText.includes(`"${script}"`)) return expandVariables(script, ctx.vars, ctx.shell);
  return expandVariables(`"${script}"`, ctx.vars, ctx.shell).slice(1, -1);
}

export function shellScriptHits(rest, ctx, scan, argText = '') {
  const depth = ctx.scriptDepth || 0;
  const invocation = shellInvocation(pathOperands(argText, rest.map((r) => unquoted(r.w)), ctx.shell));
  const named = rest.map((r) => r.w).join(' ');
  if (invocation.inline || invocation.stdin) return [];
  if (invocation.broken) return refuse(ctx, 'a shell whose arguments name no script file the scan can identify', named);
  if (invocation.script === null) return [];
  const script = scriptPath(invocation.script, argText, ctx);
  if (UNNAMEABLE.test(script)) return refuse(ctx, 'a shell script whose path a variable or a substitution supplies', named);
  if (depth >= MAX_SCRIPT_DEPTH) return refuse(ctx, 'shell scripts run more than three deep', named);
  const earlier = writtenEarlier(script, ctx);
  if (earlier === 'authored') return [];
  if (earlier) return refuse(ctx, 'a shell script that an earlier part of the same command writes, copies or moves', named);
  const read = readScriptFile(script, ctx);
  if (read.skip) return [];
  if (read.unread) return refuse(ctx, 'a shell script the scan cannot read', named);
  const options = { hit: ctx.hit, codeHit: ctx.codeHit, readScript: ctx.readScript, ambiguous: ctx.ambiguous, judgeMoveSources: ctx.judgeMoveSources, exemptByDestination: ctx.exemptByDestination, removals: ctx.removals, shell: 'bash', cwd: ctx.cwd, scriptDepth: depth + 1, ancestors: ancestry(ctx) };
  return scan(read.body, options).map((found) => ({ ...found, from: found.from || commandCwd(read.body, ctx.cwd, { upto: found.segment, shell: 'bash' }) }));
}
