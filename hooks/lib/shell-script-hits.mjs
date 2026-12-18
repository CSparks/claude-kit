// shell-script-hits.mjs — the writes a shell script file run by bash, sh, zsh, dash or ksh makes, judged from its body like a heredoc
// body (KIT-T2116, KIT-T2119).
//
//   SHELL_INTERPRETER                   the shells whose script argument is read
//   shellScriptHits(rest, ctx, scan)    -> hits of the script's body: `rest` the words after the shell word ({ w, at }), `ctx` the
//                                          scan context, `scan` scanAllShellWrites; [] for an inline `-c` string, a shell that reads
//                                          stdin, a script that stands in an adopted repo (a later ruling) or no operands at all
//
// The script is the first operand after the options (shell-invocation.mjs). It is read from the temp dir or from any path outside every
// adopted repo. Closed by default: an ambiguous hit (the gate refuses) stands for arguments that name no script, a script path a
// variable or a substitution supplies, a script that cannot be read and a chain of scripts run more than MAX_SCRIPT_DEPTH deep.

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { unreadHit } from './code-fed-hits.mjs';
import { adopted, gitRootOfFileChecked } from './paths.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { toPath } from './shell-segments.mjs';
import { shellInvocation } from './shell-invocation.mjs';

export const SHELL_INTERPRETER = /^(?:bash|sh|zsh|dash|ksh)$/i;
const MAX_SCRIPT_DEPTH = 3;
const SPAN_LENGTH = 80;
const UNNAMEABLE = /[$`]/;

const unquoted = (word) => word.replace(/^["']|["']$/g, '');
const refuse = (ctx, reason, trigger) => [unreadHit(ctx.ambiguous, { reason, at: 0, span: trigger.slice(0, SPAN_LENGTH), trigger })];

const underTemp = (abs) => {
  const rel = relative(realpathSync.native(resolve(tmpdir())), abs);
  return !rel.startsWith('..') && !isAbsolute(rel);
};

/** { body } of a script the scan may read, { skip } for one in an adopted repo, { unread } for one it may read and cannot. */
function readScriptFile(path, ctx) {
  const injected = ctx.readScript(path);
  if (injected) return { body: injected };
  try {
    const abs = resolve(ctx.cwd || process.cwd(), toPath(path));
    const real = existsSync(abs) ? realpathSync.native(abs) : abs;
    if (!underTemp(real) && adopted(gitRootOfFileChecked(real))) return { skip: true };
    return { body: readFileSync(real, 'utf8') };
  } catch {
    return { unread: true };
  }
}

export function shellScriptHits(rest, ctx, scan) {
  const depth = ctx.scriptDepth || 0;
  const invocation = shellInvocation(rest.map((r) => unquoted(r.w)));
  const named = rest.map((r) => r.w).join(' ');
  if (invocation.inline || invocation.stdin) return [];
  if (invocation.broken) return refuse(ctx, 'a shell whose arguments name no script file the scan can identify', named);
  if (invocation.script === null) return [];
  if (UNNAMEABLE.test(invocation.script)) return refuse(ctx, 'a shell script whose path a variable or a substitution supplies', named);
  if (depth >= MAX_SCRIPT_DEPTH) return refuse(ctx, 'shell scripts run more than three deep', named);
  const read = readScriptFile(invocation.script, ctx);
  if (read.skip) return [];
  if (read.unread) return refuse(ctx, 'a shell script the scan cannot read', named);
  const options = { hit: ctx.hit, codeHit: ctx.codeHit, readScript: ctx.readScript, ambiguous: ctx.ambiguous, judgeMoveSources: ctx.judgeMoveSources, exemptByDestination: ctx.exemptByDestination, removals: ctx.removals, shell: 'bash', cwd: ctx.cwd, scriptDepth: depth + 1 };
  return scan(read.body, options).map((found) => ({ ...found, from: found.from || commandCwd(read.body, ctx.cwd, { upto: found.segment, shell: 'bash' }) }));
}
