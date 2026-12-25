// clean-guard.mjs — `cargo clean` is refused while another live session or writer uses the folder it would delete (KIT-T2222).
//
//   cleanRefusal({ args, cwd, cargo, env }) -> '' when this `cargo clean` may run, else the text of the refusal
//     cargo   the real cargo, asked for the workspace's target folder
// Users of a folder are read from the kit's own records: checkout holders and file claims (checkout-holder.mjs) of the
// checkout, its superproject and its submodules, their `builds --run` records still running (detached-run.mjs), and the
// running builds and test runs that hold build cores (build-slot-store.mjs). A target folder named by --target-dir or CARGO_TARGET_DIR outside every source tree is used
// only by a running build that records it. A record that cannot be read refuses the clean.
// Not seen: a cargo started without the build shim, a program run from the target folder by hand, and a session that has
// neither written in the checkout inside the holder window, holds build cores nor has a `builds --run` going.

import { existsSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describeWriter } from '../../hooks/lib/agent-claims.mjs';
import { liveClaimants, liveHolders } from '../../hooks/lib/checkout-holder.mjs';
import { gitTry } from '../../hooks/lib/exec.mjs';
import { gitRootOfFileChecked } from '../../hooks/lib/paths.mjs';
import { sameWriterId, writerAgent, writerId, writerSession } from '../../hooks/lib/tool-writes.mjs';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { liveHolds } from './build-slot-store.mjs';
import { describeUnreadable } from './half-written.mjs';
import { targetDirOf } from './build-width.mjs';
import { compiledScope } from './cargo-scope-dirs.mjs';
import { RUN_STATUS, runsDir } from './detached-run.mjs';
import { workspaceArgs } from './cargo-metadata-read.mjs';
import { sourceRootOf } from './target-owner.mjs';

const DRY_RUN = new Set(['--dry-run', '-n']);
const MS_PER_S = 1000;
const SUBMODULE_PATH = /^\s*path\s*=\s*(.+?)\s*$/gm;

const comparable = (path) => {
  const full = existsSync(path) ? realpathSync.native(path) : resolve(path);
  const slashed = full.replace(/\\/g, '/').replace(/\/+$/, '');
  return process.platform === 'win32' ? slashed.toLowerCase() : slashed;
};
const within = (path, folder) => Boolean(path) && `${comparable(path)}/`.startsWith(`${comparable(folder)}/`);
const overlaps = (a, b) => within(a, b) || within(b, a);

const writerName = (writer) => (writer ? describeWriter({ session: writerSession(writer), agent: writerAgent(writer) }) : 'an unnamed writer');

const checkoutOf =(path) => gitRootOfFileChecked(path) || sourceRootOf(path);

// A checkout with its superproject and submodules: one workspace's target folder serves them all.
function related(tree) {
  const above = gitTry(['rev-parse', '--show-superproject-working-tree'], tree);
  const top = (above.ok && above.out.trim()) || tree;
  const modules = join(top, '.gitmodules');
  const below = existsSync(modules) ? [...readFileSync(modules, 'utf8').matchAll(SUBMODULE_PATH)].map((m) => `${top}/${m[1]}`) : [];
  return [tree, top, ...below];
}

// The `builds --run` records of a checkout still running. A run queues for at most its limit and then runs for at most
// its limit, apart from its turn for a build folder (`waitedS`), so an older record was left by a worker that died.
function liveRuns(tree) {
  const dir = runsDir(tree);
  if (!existsSync(dir)) return [];
  return readdirSync(dir).filter((name) => name.endsWith('.json'))
    .map((name) => JSON.parse(readFileSync(join(dir, name), 'utf8')))
    .filter((r) => r.status === RUN_STATUS.RUNNING && Date.now() - Date.parse(r.startedAt) < (2 * r.limitS + (r.waitedS || 0)) * MS_PER_S);
}

// The folder the clean deletes, and the checkouts whose live writers may be using it.
function reach(args, cwd, env, cargo) {
  const named = targetDirOf(args, env, '', cwd);
  if (named) {
    const root = sourceRootOf(named);
    return { target: named, trees: root ? related(checkoutOf(named)) : [] };
  }
  const where = workspaceArgs(args, cwd);
  const here = checkoutOf(where.manifest ? resolve(where.manifest, '..') : where.cwd);
  const target = compiledScope(args, cwd, cargo).targetDir;
  const there = target && sourceRootOf(target) ? checkoutOf(target) : '';
  return { target, trees: [here, there].filter(Boolean).flatMap(related) };
}

function users({ target, trees }, caller) {
  const session = writerSession(caller);
  const names = [];
  for (const tree of new Set(trees)) {
    for (const c of liveClaimants(tree, Date.now(), { strict: true })) {
      if (c.session !== session || (c.agent || '') !== writerAgent(caller)) names.push(`${describeWriter(c)}, with changes in ${tree}`);
    }
    for (const h of liveHolders(tree, Date.now(), { strict: true })) {
      if (h.session !== session) names.push(`the ${h.label || 'writer'} of session ${h.session}, writing in ${tree}`);
    }
    for (const run of liveRuns(tree)) {
      if (run.writer && session && sameWriterId(run.writer, caller)) continue;
      names.push(`${writerName(run.writer)}, with run ${run.id} in progress: ${run.command}`);
    }
  }
  for (const hold of liveHolds()) {
    // Nothing is known of a half-written hold, so its build may be using the folder.
    if (hold.unreadable) { names.push(describeUnreadable(hold)); continue; }
    if (hold.writer && session && sameWriterId(hold.writer, caller)) continue;
    // A broker or pre-push hold records no target folder: it is matched by its working folder alone.
    const onTarget = Boolean(target && hold.targetDir) && overlaps(hold.targetDir, target);
    if (!onTarget && !trees.some((tree) => within(hold.cwd, tree))) continue;
    names.push(`${writerName(hold.writer)}, running pid ${hold.pid} "${hold.label}"`);
  }
  return [...new Set(names)];
}

const refusal = (lines) => [
  '[clean-guard] refused: cargo clean deletes built programs other writers may be running (KIT-T2222).',
  ...lines,
  'Ask that session or writer first, or wait until it is done. For a build timing, set a private CARGO_TARGET_DIR outside',
  'the checkout: a new empty folder is a cold build and needs no clean.',
  'error: [clean-guard] NOT CLEANED: nothing was deleted.',
].join('\n');

export function cleanRefusal({ args, cwd, cargo, env = process.env }) {
  if (args.some((a) => DRY_RUN.has(a))) return '';
  const [session, agent] = [writerSession(env[WRITER_ENV]) || env.CLAUDE_CODE_SESSION_ID || '', writerAgent(env[WRITER_ENV])];
  try {
    const found = users(reach(args, cwd, env, cargo), writerId(session, agent));
    return found.length ? refusal(['In use by:', ...found.map((name) => `  ${name}`)]) : '';
  } catch (e) {
    return refusal([`Cannot tell whether another session is using this folder, so it is not cleaned: ${e.message}`]);
  }
}
