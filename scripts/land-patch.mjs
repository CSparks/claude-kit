#!/usr/bin/env node
// land-patch.mjs — the sanctioned way to land a backed-up patch and its untracked files (KIT-T2069). Backed-up work
// (a framework reconciliation's tracked.patch and untracked folder) is hundreds of hunks authored and judged before it was saved;
// `git apply` and `cp` of it are shell writes of source the gates refuse, and retyping it through Edit invites typos. This verb
// lands it whole and proves where it came from.
//
//   land-patch <patch> --include <pattern> [<pattern> ...] [--untracked-from <dir>] [--dry-run]
//     <patch>            a file of a backup folder under a kit-owned backup root (land-patch/manifest.mjs); its sha256 must equal
//                        the entry in that folder's manifest.txt, which must be at least an hour old
//     --include          the checkout paths to land (`*` crosses `/`; `rust/assets/rg-meshkit/` means everything below it);
//                        a hunk of any other path is left unapplied
//     --untracked-from   the backup folder of untracked files (inside the manifest's folder, paths as in the checkout): every file
//                        an include matches is copied, each checked against its manifest entry
//     --dry-run          check everything and print the plan, write nothing
//
// Refuses before writing anything: a checkout that is not adopted by the kit, is under an excluded tree, is not on main or holds
// unmerged paths; a patch or untracked file with no manifest entry or a different sha256; an include that matches nothing; a
// destination outside the checkout, behind a symlink or a hook, config or settings file; a patch over PATCH_MAX_BYTES. Git is the
// only parser of the patch: the paths judged are the ones `git apply --numstat -z` lists, and the same bytes (read once, hashed,
// then given on stdin) go to `git apply --3way --include=...` in the checkout root, so a conflict is left as markers with the path
// unmerged and every conflicting file is printed. Every GIT_* variable is dropped first. An untracked file whose path holds different bytes is never overwritten: it is printed as a conflict.
// The files written are credited to the write ledger so the hand-write check does not blame the call, and a landing record lets the
// call's agent own them (hooks/lib/landing-record.mjs). Exit 0 landed clean, 1 refused, failed or left conflicts.

import { existsSync, readFileSync, statSync } from 'node:fs';
import { basename, join } from 'node:path';
import { recordLanding } from '../hooks/lib/landing-record.mjs';
import { hashOf } from '../hooks/lib/tool-writes.mjs';
import { isMain } from './is-main.mjs';
import { applyPatch, patchTargets, scrubGitEnv } from './land-patch/apply.mjs';
import { includeMatcher, parseLandPatchArgs } from './land-patch/args.mjs';
import { landingCheckout } from './land-patch/checkout.mjs';
import { ageProblem, entryKey, trustedManifest, verifyBytes } from './land-patch/manifest.mjs';
import { copyUntracked, destinationProblem, planUntracked } from './land-patch/untracked.mjs';

const SHOWN = 25;
const PATCH_MAX_BYTES = 1 << 26;
const shown = (items) => items.slice(0, SHOWN).map((i) => `  ${i}`).concat(items.length > SHOWN ? [`  +${items.length - SHOWN} more`] : []);

function patchBytes(file) {
  const { size } = statSync(file);
  if (size > PATCH_MAX_BYTES) throw new Error(`${file} is ${size} bytes, over the ${PATCH_MAX_BYTES} byte limit: split the backup`);
  return readFileSync(file);
}

function preflight(args, cwd, trust) {
  const checkout = landingCheckout(cwd);
  if (checkout.problem) return { problems: [checkout.problem] };
  const bytes = patchBytes(args.patch);
  const trusted = trustedManifest(args.patch, trust);
  if (trusted.problem) return { problems: [trusted.problem] };
  const { manifest } = trusted;
  const now = trust.now ?? Date.now();
  const patchProblem = ageProblem(args.patch, statSync(args.patch), now) || verifyBytes(manifest, args.patch, bytes);
  if (patchProblem) return { problems: [patchProblem] };
  const matches = includeMatcher(args.includes);
  const targets = patchTargets({ root: checkout.root, bytes, includes: args.includes });
  const problems = targets.map((rel) => destinationProblem(rel, join(checkout.root, rel), checkout.root)).filter(Boolean);
  let untracked = { copy: [], same: [], conflicts: [], problems: [] };
  if (args.untrackedFrom) {
    if (entryKey(manifest, args.untrackedFrom).startsWith('./..')) problems.push(`${args.untrackedFrom} is outside the backup folder ${manifest.dir}`);
    else untracked = planUntracked({ dir: args.untrackedFrom, root: checkout.root, realRoot: checkout.root, manifest, matches, now });
  }
  problems.push(...untracked.problems);
  if (!targets.length && !untracked.copy.length && !untracked.same.length && !untracked.conflicts.length) problems.push(`no path of the patch${args.untrackedFrom ? ' or the untracked folder' : ''} matches ${args.includes.join(' ')}`);
  return { checkout, manifest, bytes, targets, untracked, problems };
}

function credited(root, paths) {
  return paths.filter((rel) => existsSync(join(root, rel))).map((rel) => ({ p: rel, h: hashOf(readFileSync(join(root, rel))) }));
}

/** `trust` ({ roots, now }) is the caller's: the command line has no flag for it, so a call cannot widen what a manifest may vouch for. */
export function landPatch(argv, { out = process.stdout, err = process.stderr, cwd = process.cwd(), trust = {} } = {}) {
  try {
    scrubGitEnv();
    const args = parseLandPatchArgs(argv, cwd);
    const plan = preflight(args, cwd, trust);
    if (plan.problems.length) {
      err.write(`land-patch: refused, nothing written:\n${shown(plan.problems).join('\n')}\n`);
      return 1;
    }
    const { checkout, manifest, bytes, targets, untracked } = plan;
    const summary = `${targets.length} tracked path(s), ${untracked.copy.length} untracked file(s) to copy, ${untracked.same.length} already there, ${untracked.conflicts.length} untracked conflict(s)`;
    if (args.dryRun) {
      out.write(`land-patch (dry run, nothing written): sha256 of ${basename(args.patch)} matches the manifest; ${summary}; hunk conflicts show only in the real run\n${shown([...targets.map((t) => `apply ${t}`), ...untracked.copy.map((c) => `copy ${c.rel}`), ...untracked.conflicts.map((c) => `conflict ${c.rel}`)]).join('\n')}\n`);
      return 0;
    }
    const applied = targets.length ? applyPatch({ root: checkout.root, bytes, includes: args.includes }) : { state: 'clean', conflicts: [], report: [] };
    if (applied.state === 'failed') {
      err.write(`land-patch: git apply --3way refused the patch, nothing written (the untracked files were not copied either):\n${shown(applied.report).join('\n')}\n`);
      return 1;
    }
    const copied = copyUntracked(untracked.copy);
    const clean = targets.filter((t) => !applied.conflicts.includes(t));
    recordLanding(checkout.key, { unit: basename(manifest.dir), files: credited(checkout.root, [...clean, ...copied]) });
    const conflicts = [...applied.conflicts.map((c) => `${c}  (unmerged: conflict markers in the file)`), ...untracked.conflicts.map((c) => `${c.rel}  (${c.why})`)];
    out.write(`land-patch: ${basename(manifest.dir)}: ${targets.length} tracked path(s) applied (${applied.state}), ${copied.length} untracked file(s) copied, ${untracked.same.length} already there\n`);
    if (conflicts.length) err.write(`land-patch: ${conflicts.length} conflict(s), listed whole:\n${conflicts.map((c) => `  ${c}`).join('\n')}\n  Resolve each with Edit or Write, then \`git add -- <path>\`.\n`);
    return conflicts.length ? 1 : 0;
  } catch (e) {
    err.write(`land-patch: ${e.message}\n`);
    return 1;
  }
}

if (isMain(import.meta.url)) process.exit(landPatch(process.argv.slice(2)));
