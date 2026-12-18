// shell-script-hits.mjs — the writes a shell script file run by bash, sh, zsh, dash or ksh makes, judged from its body like a heredoc
// body (KIT-T2116), and `git merge-file`, which rewrites its first file in place.
//
//   SHELL_INTERPRETER                   the shells whose script argument is read
//   shellScriptHits(rest, ctx, scan)    -> hits of the script's body: `rest` the words after the shell word ({ w, at }), `ctx` the
//                                          scan context, `scan` scanAllShellWrites; [] for an inline `-c` string, a script the reader
//                                          cannot return (readScript: the scratch-script reader) or a chain of scripts run too deep
//   mergeFileHits(text, hit)            -> [hit] of the file a `git merge-file` call in a git-led segment rewrites; [] with -p or --stdout

import { commandCwd } from './shell-cwd.mjs';

export const SHELL_INTERPRETER = /^(?:bash|sh|zsh|dash|ksh)$/i;
const INLINE = /^-[A-Za-z]*c[A-Za-z]*$/;
const STDOUT_FLAGS = /^(?:-p|--stdout)$/;
const MAX_SCRIPT_DEPTH = 3;

const unquoted = (word) => word.replace(/^["']|["']$/g, '');

export function shellScriptHits(rest, ctx, scan) {
  const depth = ctx.scriptDepth || 0;
  const operands = rest.map((r) => r.w);
  if (depth >= MAX_SCRIPT_DEPTH || operands.some((o) => INLINE.test(o))) return [];
  const script = operands.find((o) => !o.startsWith('-'));
  const body = script ? ctx.readScript(unquoted(script)) : '';
  if (!body) return [];
  const options = { hit: ctx.hit, codeHit: ctx.codeHit, readScript: ctx.readScript, ambiguous: ctx.ambiguous, judgeMoveSources: ctx.judgeMoveSources, exemptByDestination: ctx.exemptByDestination, removals: ctx.removals, shell: 'bash', cwd: ctx.cwd, scriptDepth: depth + 1 };
  return scan(body, options).map((found) => ({ ...found, from: found.from || commandCwd(body, ctx.cwd, { upto: found.segment, shell: 'bash' }) }));
}

const MERGE_FILE_ARGS = /^\s*(?:\w+=\S*\s+)*git\s+(?:(?:-[Cc]\s+\S+|--[\w-]+(?:=\S+)?)\s+)*merge-file\b([^;|&\n<>]*)/i;

/** The hit of a `git merge-file` call in a git-led segment: its first file is rewritten in place unless -p or --stdout sends it to stdout. */
export function mergeFileHits(text, hit) {
  const operands = (MERGE_FILE_ARGS.exec(text)?.[1] || '').split(/\s+/).filter(Boolean);
  if (operands.some((o) => STDOUT_FLAGS.test(o))) return [];
  const target = unquoted(operands.find((o) => !o.startsWith('-')) || '');
  return [hit(target)].filter(Boolean);
}
