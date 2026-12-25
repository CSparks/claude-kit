// commit-agent-claims.mjs — a commit takes no path another live writer holds uncommitted work in (KIT-T1256). Every writer of a
// checkout shares ONE git index: a file another agent staged rides into this agent's commit under its message. The session
// write ledger cannot tell two agents of one session apart, so this reads the per-writer claims (checkout-holder.mjs): a path
// is foreign when another live writer's claim on it stands (dirty, uncommitted since the claim, agent-claims.mjs) and this
// writer holds none. Store (.ai/) paths are never judged. A submodule gitlink is claimed by the writer that committed inside
// the submodule (claimSubmodulePin) and judged by the pointer it records: dirty files inside the submodule never count, and
// a pointer to a commit a remote-tracking branch of the submodule holds is published work that no claim refuses (KIT-T1497).
//
//   foreignClaims({ tree, session, agent, paths, now }) -> [{ rel, claimants }] paths of `paths` held by another live writer
//   unclaimedStaged({ tree, session, agent, paths, now }) -> [{ rel, claimants }] staged paths this writer holds no claim on, while another
//                                                         writer is live (a bare commit, -a or an unread call takes them all; KIT-T1717)
//   unclaimedStagedMessage({ found, staged, messageArg, footer }) -> the block message: the claimed and the unclaimed paths in two groups
//                                                         and the commit by explicit path (`git commit -m <msg> -- <paths>`)
//   claimSubmodulePin({ subRoot, session, agent, label }) -> claim the gitlink of `subRoot` in its superproject (KIT-T1257)
//   foreignClaimMessage({ found, paths, messageArg, footer }) -> the block message: who holds what, and the commit that leaves
//                                                             their staged work staged (a commit by explicit path)

import { claimFile, liveClaimants } from '../../lib/checkout-holder.mjs';
import { claimConflicts, describeWriter, sameWriter } from '../../lib/agent-claims.mjs';
import { git } from '../../lib/exec.mjs';
import { adopted } from '../../lib.mjs';
import { repoRelative, sessionWrites } from '../../turn-writes.mjs';
import { gitlinkPaths, stagedPin, treePin, worktreePin } from './gitlinks.mjs';
import { pinPublished } from './push-pins.mjs';
import { STAGED_PATCH_ROUTE } from './commit-staged-patch.mjs';

const STORE_DIR = '.ai/';
const MAX_SHOWN = 10;
const POINTER_NOTE = ' (the pointer: that writer\'s commit inside the submodule moved it and no remote branch of the submodule holds it yet; push the submodule first)';

// The commit a gitlink in `paths` would record: the staged pointer when it moves, else the checked-out submodule's HEAD
// (a pathspec commit takes the work tree). A pointer whose commit a remote-tracking branch holds is published work.
const publishedPointer = (tree, rel) => {
  try {
    const staged = stagedPin(tree, rel);
    const recorded = staged && staged !== treePin(tree, 'HEAD', rel) ? staged : worktreePin(tree, rel) || staged;
    return Boolean(recorded) && pinPublished(tree, rel, recorded);
  } catch {
    return false;
  }
};

export function foreignClaims({ tree, session, agent = '', paths, now = Date.now() }) {
  const mine = liveClaimants(tree, now).filter((c) => sameWriter(c, session, agent));
  const links = new Set(gitlinkPaths(tree));
  return paths
    .filter((rel) => !rel.startsWith(STORE_DIR) && !mine.some((c) => Object.hasOwn(c.claims || {}, rel)))
    .filter((rel) => !(links.has(rel) && publishedPointer(tree, rel)))
    .flatMap((rel) => {
      const claimants = claimConflicts({ tree, session, agent, rel, now });
      return claimants.length ? [{ rel, claimants, pointer: links.has(rel) }] : [];
    });
}

/**
 * The staged paths a commit that takes the whole index would carry although this writer holds no claim on them, while another
 * live writer exists (KIT-T1717): [{ rel, claimants }], claimants being the other live writers that claim the path (none when
 * nobody does: a `git rm`, `git mv` or `cp` leaves no write claim). Store paths are never judged.
 */
export function unclaimedStaged({ tree, session, agent = '', paths, now = Date.now() }) {
  const live = liveClaimants(tree, now);
  const others = live.filter((c) => !sameWriter(c, session, agent));
  if (!others.length) return [];
  const mine = live.filter((c) => sameWriter(c, session, agent));
  // A main thread no sibling agent shares its session with can trust the session's own write ledger (a shell-written file has no claim).
  const ledger = agent || others.some((c) => c.session === session) ? new Set() : sessionWrites(tree, session);
  return paths
    .filter((rel) => !rel.startsWith(STORE_DIR) && !ledger.has(rel) && !mine.some((c) => Object.hasOwn(c.claims || {}, rel)))
    .map((rel) => ({ rel, claimants: others.filter((c) => Object.hasOwn(c.claims || {}, rel)) }));
}

const quoted = (p) => (/\s/.test(p) ? `"${p}"` : p);

export function unclaimedStagedMessage({ found, staged, messageArg, footer }) {
  const listed = new Set(found.map((f) => f.rel));
  const own = staged.filter((p) => !listed.has(p)).map(quoted);
  const claimed = found.filter((f) => f.claimants.length);
  const unclaimed = found.filter((f) => !f.claimants.length);
  const shown = (list) => [...list.slice(0, MAX_SHOWN), ...(list.length > MAX_SHOWN ? [`  +${list.length - MAX_SHOWN} more`] : [])];
  return [
    '',
    `BLOCKED: ${found.length} staged path(s) this commit takes that you do not claim, while another writer is live in this checkout (KIT-T1717).`,
    '',
    ...(claimed.length ? ['Claimed by another live writer:', ...shown(claimed.map((f) => `  ${f.rel}: ${f.claimants.map(describeWriter).join(' and ')}`))] : []),
    ...(unclaimed.length ? ['Staged by no recorded writer (a git rm, git mv or copy leaves no claim): another writer\'s, or yours; if it is yours, name it after `--`:', ...shown(unclaimed.map((f) => `  ${f.rel}`))] : []),
    '',
    'Every writer of this checkout shares one git index, so a bare `git commit` takes all of it under your message.',
    'A commit by explicit path takes only those paths and leaves the rest staged:',
    `  git commit ${messageArg} -- ${own.length ? own.slice(0, MAX_SHOWN).join(' ') : '<your own paths>'}${own.length > MAX_SHOWN ? ' ...' : ''}`,
    'Do not `git restore --staged` their paths: that unstages their work.',
    'Their paths intended (you are finishing that writer\'s work): add [commit-foreign: <reason>] to the message.',
    ...STAGED_PATCH_ROUTE,
    '',
    footer,
  ].join('\n');
}

/**
 * A commit made inside a submodule moves its pin in the superproject: the committing writer claims the gitlink there, so
 * another writer's commit of the superproject does not carry the pin (a staged gitlink has no file for a write claim).
 * No-op when `subRoot` is no submodule.
 */
export function claimSubmodulePin({ subRoot, session, agent = '', label = '' }) {
  try {
    const superRoot = git(['rev-parse', '--show-superproject-working-tree'], subRoot).trim();
    const rel = superRoot && adopted(superRoot) ? repoRelative(superRoot, subRoot) : '';
    if (rel) claimFile({ tree: git(['rev-parse', '--show-toplevel'], superRoot).trim(), session, agent, label, rel, head: git(['rev-parse', 'HEAD'], superRoot).trim() });
  } catch {
    /* a claim is best-effort */
  }
}

export function foreignClaimMessage({ found, paths, messageArg, footer }) {
  const foreign = new Set(found.map((f) => f.rel));
  const own = paths.filter((p) => !foreign.has(p)).map((p) => (/\s/.test(p) ? `"${p}"` : p));
  const more = (list) => (list.length > MAX_SHOWN ? [`  +${list.length - MAX_SHOWN} more`] : []);
  return [
    '',
    `BLOCKED: ${found.length} path(s) this commit would take are uncommitted work of another live writer (KIT-T1256).`,
    '',
    ...found.slice(0, MAX_SHOWN).map((f) => `  ${f.rel}: ${f.claimants.map(describeWriter).join(' and ')}${f.pointer ? POINTER_NOTE : ''}`),
    ...more(found),
    '',
    'Every writer of this checkout shares one git index, so a bare `git commit` (or one after your `git add`) takes what',
    'they staged under your message. A commit by explicit path takes only those paths and leaves their staged work staged:',
    `  git commit ${messageArg} -- ${own.length ? own.slice(0, MAX_SHOWN).join(' ') : '<your own paths>'}${own.length > MAX_SHOWN ? ' ...' : ''}`,
    'Do not `git restore --staged` their paths: that unstages their work.',
    'Their paths intended (you are finishing that writer\'s work): add [commit-foreign: <reason>] to the message.',
    ...STAGED_PATCH_ROUTE,
    '',
    footer,
  ].join('\n');
}
