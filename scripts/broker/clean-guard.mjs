// clean-guard.mjs — `cargo clean` is refused while another live session or writer uses the folder it would delete (KIT-T2222).
//
//   cleanRefusal({ tool, args, cwd, cargo, env }) -> '' when the command may run, else the text of the refusal
//     cargo   the real cargo, asked for the workspace's target folder
// Users of a folder are read from the kit's own records: checkout holders and file claims (checkout-holder.mjs) of the
// checkout, its superproject and its submodules, and the running builds and test runs that hold build cores
// (build-slot-store.mjs). A target folder named by --target-dir or CARGO_TARGET_DIR outside every source tree is used
// only by a running build that records it. A record that cannot be read refuses the clean.
// Not seen: a cargo started without the build shim, a program run from the target folder by hand, and a session that has
// neither written in the checkout inside the holder window nor holds build cores.

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describeWriter } from '../../hooks/lib/agent-claims.mjs';
import { liveClaimants, liveHolders } from '../../hooks/lib/checkout-holder.mjs';
import { gitTry } from '../../hooks/lib/exec.mjs';
import { gitRootOfFileChecked } from '../../hooks/lib/paths.mjs';
import { sameWriterId, writerAgent, writerId, writerSession } from '../../hooks/lib/tool-writes.mjs';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { classify } from './build-classify.mjs';
import { liveHolds } from './build-slot-store.mjs';
import { targetDirOf } from './build-width.mjs';
import { compiledScope } from './cargo-scope-dirs.mjs';
import { workspaceArgs } from './cargo-metadata-read.mjs';
import { sourceRootOf } from './target-owner.mjs';

const DRY_RUN = new Set(['--dry-run', '-n']);
const SUBMODULE_PATH = /^\s*path\s*=\s*(.+?)\s*$/gm;

const comparable = (path) => {
  const full = existsSync(path) ? realpathSync.native(path) : resolve(path);
  const slashed = full.replace(/\\/g, '/').replace(/\/+$/, '');
  return process.platform === 'win32' ? slashed.toLowerCase() : slashed;
};
const within = (path, folder) => Boolean(path) && `${comparable(path)}/`.startsWith(`${comparable(folder)}/`);
const overlaps = (a, b) => within(a, b) || within(b, a);

const checkoutOf = (path) => gitRootOfFileChecked(path) || sourceRootOf(path);

// A checkout with its superproject and submodules: one workspace's target folder serves them all.
function related(tree) {
  const above = gitTry(['rev-parse', '--show-superproject-working-tree'], tree);
  const top = (above.ok && above.out.trim()) || tree;
  const modules = join(top, '.gitmodules');
  const below = existsSync(modules) ? [...readFileSync(modules, 'utf8').matchAll(SUBMODULE_PATH)].map((m) => `${top}/${m[1]}`) : [];
  return [tree, top, ...below];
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
  }
  for (const hold of liveHolds()) {
    if (hold.writer && session && sameWriterId(hold.writer, caller)) continue;
    const onTarget = target ? !hold.targetDir || overlaps(hold.targetDir, target) : false;
    if (!onTarget && !trees.some((tree) => within(hold.cwd, tree))) continue;
    const who = hold.writer ? describeWriter({ session: writerSession(hold.writer), agent: writerAgent(hold.writer) }) : 'an unnamed writer';
    names.push(`${who}, running pid ${hold.pid} "${hold.label}"`);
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

export function cleanRefusal({ tool, args, cwd, cargo, env = process.env }) {
  if (tool !== 'cargo' || args.some((a) => DRY_RUN.has(a))) return '';
  if (classify(tool, args, cwd).sub !== 'clean') return '';
  const [session, agent] = [writerSession(env[WRITER_ENV]) || env.CLAUDE_CODE_SESSION_ID || '', writerAgent(env[WRITER_ENV])];
  try {
    const found = users(reach(args, cwd, env, cargo), writerId(session, agent));
    return found.length ? refusal(['In use by:', ...found.map((name) => `  ${name}`)]) : '';
  } catch (e) {
    return refusal([`Cannot tell whether another session is using this folder, so it is not cleaned: ${e.message}`]);
  }
}
