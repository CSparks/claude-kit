// push-gate.mjs — a `git push` inside `builds --run` runs the repo's pre-push gate first, then pushes (KIT-T1766).
// A long hook inside `git push` outlives the connection git opened first: the gate prints "green", the push dies with
// SIGPIPE (exit 141) and nothing reaches the remote. Running the hook before the push, with the stdin line and arguments
// the push will give it, lets a gate that stamps its green run (rapid-game's rg-gate-green.json) pass the push at once.
//
//   withPushGate(command) -> the command, preceded by a shell function `git` when the text names `git ... push`;
//     the function runs this file before every `git` call that names `push` (the shell the run uses defines it for the whole command).
//   gateForPush(argv, cwd?) -> exit code. argv = the arguments of one git call. 0 = nothing to do or the hook passed;
//     a push that cannot be resolved to one plain branch update (push-args.mjs, a delete, a tag) is left to git itself.
//   Run as `node push-gate.mjs <git args>`: the exit code is the hook's; non-zero stops the function before the push.

import { spawnSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../is-main.mjs';
import { git, revParse } from './git.mjs';
import { holdLocks } from './locks.mjs';
import { prePushHookArgv, withoutGitEnv } from './prepush.mjs';
import { parsePushArgs } from './push-args.mjs';

const SELF = fileURLToPath(import.meta.url);
const NAMES_A_PUSH = /\bgit\b[^\n]*\bpush\b/;
const HEADS = 'refs/heads/';
const REFS = 'refs/';
const FAILED = 1;

const currentBranch = (cwd) => git(['symbolic-ref', '--quiet', '--short', 'HEAD'], cwd).out;
const configured = (cwd, key) => git(['config', '--get', key], cwd).out;

// The branch update a push with this remote and refspec sends: { remote, dst, local } or null.
export function resolveUpdate(cwd, { remote, refspecs }) {
  if (refspecs.length > 1) return null;
  const branch = currentBranch(cwd);
  const [src, named] = refspecs.length ? refspecs[0].replace(/^\+/, '').split(':') : [branch, configured(cwd, `branch.${branch}.merge`).replace(HEADS, '') || branch];
  const dst = named || (src === 'HEAD' ? branch : src);
  if (!src || !dst || (dst.startsWith(REFS) && !dst.startsWith(HEADS))) return null;
  const local = revParse(cwd, `${src}^{commit}`);
  const name = remote || configured(cwd, `branch.${branch}.remote`) || 'origin';
  return local ? { remote: name, dst: dst.replace(HEADS, ''), local } : null;
}

// The tip the remote holds, which is what git hands the hook as the old value; the tracking ref when the remote cannot be asked.
function remoteTip(cwd, remote, dst) {
  const listed = git(['ls-remote', remote, `${HEADS}${dst}`], cwd);
  return listed.code === 0 ? listed.out.split(/\s+/)[0] : revParse(cwd, `refs/remotes/${remote}/${dst}`);
}

export function gateForPush(argv, cwd = process.cwd()) {
  const parsed = parsePushArgs(argv);
  if (!parsed) return 0;
  const dir = resolve(cwd, ...parsed.dirs);
  const update = resolveUpdate(dir, parsed);
  if (!update) return 0;
  const stdinPath = join(tmpdir(), `push-gate-${process.pid}.stdin`);
  const hook = prePushHookArgv({ cwd: dir, ...update, remoteSha: remoteTip(dir, update.remote, update.dst), stdinPath });
  console.log(`push-gate: running the pre-push hook before git push to ${update.remote} ${update.dst}, so the push finds its stamp`);
  try {
    const status = holdLocks(dir, () => spawnSync(hook[0], hook.slice(1), { cwd: dir, env: withoutGitEnv(), stdio: ['ignore', 'inherit', 'inherit'], windowsHide: true }).status ?? FAILED);
    if (status !== 0) console.log(`push-gate: the pre-push hook refused (exit ${status}); nothing was pushed`);
    return status;
  } finally {
    rmSync(stdinPath, { force: true });
  }
}

const shellQuote = (p) => `'${p.replace(/\\/g, '/').replace(/'/g, "'\\''")}'`;

export function withPushGate(command, { node = process.execPath, script = SELF } = {}) {
  if (!NAMES_A_PUSH.test(command)) return command;
  const gate = `git() { case " $* " in *" push "*) ${shellQuote(node)} ${shellQuote(script)} "$@" || return $?;; esac; command git "$@"; }`;
  return `${gate}\n${command}`;
}

if (isMain(import.meta.url)) process.exit(gateForPush(process.argv.slice(2)));
