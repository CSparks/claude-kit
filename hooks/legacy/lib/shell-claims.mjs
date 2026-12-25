// shell-claims.mjs — which of the paths a shell call removed or moved the calling writer may claim (KIT-T1721). Git leaves no
// author on a `git rm` or `git mv`, and every shell call whose window overlaps the move sees it in `git status`, so the
// writers of one session cannot be told apart by timing. The claim ledger settles it: a path another live writer holds a
// standing claim on is never credited to the caller, and a move whose source another writer holds moves that claim with the
// file (the holder's own call claims the destination), so a move transfers the holder's claim and credits nobody else.
//
//   claimablePaths({ tree, session, agent, paths, moves, now }) -> [rel] the paths of the call the caller may claim
//     paths: every path the call removed or moved (both sides of a move); moves: [{ dest, orig }] the renames among them

import { liveClaimants } from '../../lib/checkout-holder.mjs';
import { sameWriter } from '../../lib/agent-claims.mjs';
import { committedSince } from '../../lib/session-overlap.mjs';

export function claimablePaths({ tree, session, agent = '', paths, moves = [], now = Date.now() }) {
  const others = liveClaimants(tree, now).filter((c) => !sameWriter(c, session, agent));
  const heldElsewhere = (rel) => others.some((c) => Object.hasOwn(c.claims || {}, rel) && !committedSince(tree, rel, c.claims[rel]));
  const followsHolder = new Set(moves.filter(({ orig }) => heldElsewhere(orig)).flatMap(({ dest, orig }) => [dest, orig]));
  return paths.filter((rel) => !followsHolder.has(rel) && !heldElsewhere(rel));
}
