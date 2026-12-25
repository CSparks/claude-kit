#!/usr/bin/env node
// PreToolUse (Bash|PowerShell) — block a `git commit` of code that isn't tied to the
// plan-of-record / a ticket. exit 2 = block, 0 = allow. No-ops on unadopted repos.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { payload, git, gitRoot, adopted, pathExcluded, excludeFooter, ID_CITE_SRC } from '../lib.mjs';
import { isDataRepo, dataProjectsSpanned } from '../data-repo.mjs';
import { turnWrites, turnStartMs, foreignPaths, recordSubmoduleActivity } from '../turn-writes.mjs';
import { holdKinds, holdRemedy, pendingHandWrites } from '../lib/hand-writes.mjs';
import { pathspecFiles, pathspecStatus, sameCommandAdds } from './lib/commit-files.mjs';
import { commitSpec } from './lib/commit-spec.mjs';
import { commitCall, firstGitCall } from '../lib/git-calls.mjs';
import { foreignCiteProblem } from '../lib/commit-cite-keys.mjs';
import { uncheckedRefusal } from './lib/unchecked-writes.mjs';
import { commitMessagePath, commitMessageText, unreadableMessageFile } from './lib/commit-message.mjs';
import { messageFileProblem } from './lib/message-file-owner.mjs';
import { writerId } from '../lib/tool-writes.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { shellOfTool } from '../lib/shell-segments.mjs';
import { payloadStartDir } from '../lib/shell-cwd.mjs';
import { isKitCheckout } from '../lib/kit-checkout.mjs';
import { overlapLines } from '../lib/session-overlap.mjs';
import { overlappingHolders } from '../lib/live-claims.mjs';
import { claimSubmodulePin, foreignClaimMessage, foreignClaims, unclaimedStaged, unclaimedStagedMessage } from './lib/commit-agent-claims.mjs';
import { STAGED_PATCH_ROUTE, stagedPatchVerdict } from './lib/commit-staged-patch.mjs';
import { gitlinkPaths } from './lib/gitlinks.mjs';
import { pinCiteMessage, pinCiteProblems } from './lib/pin-cite.mjs';
import { pinRestoreMessage, pinRestoreProblems } from './lib/pin-restore.mjs';
import { overlaps } from '../lib/path-overlap.mjs';
import { isGeneratedPath } from '../lib/source-path.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CODE = new Set(
  'ts tsx js jsx mjs cjs rs py go java rb php cs swift kt c cc cpp cxx h hpp css scss sass less vue svelte sql'.split(' '),
);
// Foreign staged paths listed before the warning collapses to a "+N more" tail.
const MAX_FOREIGN = 10;
// What a held file's line says beside its path, by why it is held (lib/hand-writes.mjs holdKinds).
const HOLD_NOTES = {
  shell: '',
  codex: '  (a Codex patch record accounts for this change)',
  unjudged: '  (changed since a shell call the hand-write check could not finish)',
};
const COMMIT_FOREIGN_ESCAPE = /\[commit-foreign:\s*[^\]\s][^\]]*\]/i;
const ADD_SUBCOMMANDS = ['add', 'stage'];
const fault = (check, error) => checkFault('commit-gate', check, error);

const p = await payload();
const command = (p.tool_input && p.tool_input.command) || '';
const shell = shellOfTool(p.tool_name);
// KIT-T1174: a commit is a parsed git call (git-calls.mjs), so every spelling of `-C`, global option and wrapper reaches the gate.
const startDir = payloadStartDir(p);
const commit = commitCall(command, { shell, cwd: startDir });
const isCommit = commit !== null;
// `git add -A` / `git add .` with no pathspec limit. -A is TREE-WIDE regardless of cwd, so in
// the shared data repo it stages every project's subtree, not the one being worked (KIT-T230).
// KIT-T1159: one parser (commit-files.mjs) reads every add, `-c k=v`, `--git-dir` and `stage` forms included.
const adds = sameCommandAdds(command, { shell });
const isBareAdd = adds.includes('.');
if (!isCommit && !isBareAdd) process.exit(0);

// The call runs in the repo the command targets, not the session cwd: the `cd` segments and `-C` options before it.
const targetDir = (commit ?? firstGitCall(command, ADD_SUBCOMMANDS, { shell, cwd: startDir }))?.dir ?? startDir;
const root = gitRoot(targetDir);
// The message a `-F <file>` commit carries is part of what the commit cites (KIT-T1097).
const cited = `${command}\n${commitMessageText(command, targetDir, shell)}`;
const dataRepo = isDataRepo(root);
// A commit made inside a submodule marks its gitlink as this session's in the superproject.
if (isCommit) {
  try { recordSubmoduleActivity(root, p.session_id); } catch { /* ledger is best-effort */ }
  claimSubmodulePin({ subRoot: root, session: p.session_id, agent: subagentId(p), label: p.agent_type || '' });}

// KIT-T230: warn on a tree-wide add in the shared data repo, BEFORE the adopted() gate — the
// data repo's own root holds `projects/`, not `.ai`, so it is never "adopted".
if (isBareAdd && dataRepo) {
  process.stderr.write(
    [
      '',
      '⚠ tree-wide `git add` in the shared workflow-data repo (claude-kit-data).',
      '',
      '  -A / . stage the WHOLE repo regardless of cwd, so this sweeps every other',
      "  project's subtree — including a live session's half-written edits — into your commit.",
      '',
      '  Add by explicit pathspec instead:',
      '    git -C <data-repo> add -- projects/<name>',
      '',
    ].join('\n'),
  );
}
if (!isCommit) process.exit(0);
if (!adopted(root) && !dataRepo) process.exit(0);
// KIT-T1135: a message file another agent of the session last wrote is not this agent's message.
const messageFile = commitMessagePath(command, targetDir, shell);
const messageOwnedByAnother = messageFile && !pathExcluded(root, 'commit-message-file', messageFile)
  ? messageFileProblem(messageFile, writerId(p.session_id, subagentId(p)), excludeFooter('commit-message-file'))
  : '';
if (messageOwnedByAnother) {
  process.stderr.write(messageOwnedByAnother);
  process.exit(2);
}
// Centralized data (D-008): the plan-of-record lives in claude-kit-data, not this repo,
// so it can't be touched in this commit — the gate is cite-only here.
const centralized = existsSync(join(root, '.claude-project'));

const lines = (s) => s.split('\n').map((x) => x.trim()).filter(Boolean);
const uniq = (a) => [...new Set(a)];

// KIT-T1158: a `git add` earlier in the same command has not run when this hook does; its pathspecs name files the
// commit will carry. -uall lists an untracked directory file by file, so it is judged by its files, not as `dir/`.
// Untracked entries stay in every judged set (fail-closed, KIT-T1159).
const statusAll = (paths) => pathspecStatus(root, paths);
const addedFiles = () => (adds.length ? pathspecFiles(statusAll(adds), { staged: true }) : []);

// KIT-T052: judge the COMMIT'S file set, not the whole dirty tree (commit-spec.mjs): an explicit pathspec by git's own
// matching, -a/--all by the tracked and staged changes, a bare commit by the staged set, an unread call by the whole tree.
const spec = commitSpec(commit);
let changed;
if (spec.mode === 'paths') {
  changed = uniq(pathspecFiles(statusAll(spec.paths), { staged: true }));
} else if (spec.mode === 'staged') {
  changed = uniq([...lines(git(['-C', root, 'diff', '--cached', '--name-only'])), ...addedFiles()]);
} else if (spec.mode === 'all') {
  changed = uniq([
    ...lines(git(['-C', root, 'diff', '--name-only', 'HEAD'])),
    ...lines(git(['-C', root, 'diff', '--cached', '--name-only'])),
    ...addedFiles(),
  ]);
} else {
  changed = uniq([
    ...lines(git(['-C', root, 'diff', '--name-only', 'HEAD'])),
    ...lines(git(['-C', root, 'diff', '--cached', '--name-only'])),
    ...lines(git(['-C', root, 'ls-files', '--others', '--exclude-standard'])),
  ]);
}
if (!changed.length) process.exit(0);

// KIT-T230: in the shared data repo, a commit spanning more than one `projects/<name>/` subtree
// publishes another live session's in-flight edits under this project's label. Hard block — the
// fix is always a pathspec, and the damage (pushed, mislabeled, mid-edit) is not undoable in place.
if (dataRepo) {
  const spanned = dataProjectsSpanned(changed);
  if (spanned.length > 1) {
    process.stderr.write(
      [
        '',
        `BLOCKED: this commit spans ${spanned.length} project subtrees of the shared workflow-data repo.`,
        '',
        ...spanned.map((n) => `  projects/${n}`),
        '',
        "Another session's in-flight edits would be published under this commit's label.",
        'Commit ONE project subtree at a time:',
        '  git -C <data-repo> add    -- projects/<name>',
        '  git -C <data-repo> commit -m "<msg>" -- projects/<name>',
        '',
      ].join('\n'),
    );
    process.exit(2);
  }
}
if (!adopted(root)) process.exit(0);

const fromWorktree = (f) => spec.mode !== 'staged' || adds.includes('.') || overlaps(adds, [f]);

// KIT-T1954, report-only: logged once every check has allowed the commit, so it can neither refuse one nor undo a refusal.
try {
  const { logStagedProvenance } = await import('../lib/staged-provenance.mjs');
  const unread = spec.mode === 'tree';
  process.once('exit', (code) => {
    if (code !== 0) return;
    const paths = unread ? lines(git(['-C', root, 'diff', '--cached', '--name-only'])) : changed;
    logStagedProvenance({ root, paths, fromWorktree: unread ? () => false : fromWorktree, session: p.session_id });
  });
} catch (e) {
  await fault('staged-provenance', e);
}

// KIT-T1363: a commit that moves a submodule pointer names the sha it records; the pin-sha ignore key lifts it.
try {
  const links = new Set(gitlinkPaths(root));
  const pins = changed.filter((f) => links.has(f) && !pathExcluded(root, 'pin-sha', f));
  const unnamed = pins.length ? pinCiteProblems({ root, paths: pins, message: cited, fromWorktree }) : [];
  if (unnamed.length) {
    process.stderr.write(pinCiteMessage(unnamed, excludeFooter('pin-sha'), { wholeTreeAdd: adds.includes('.') }));
    process.exit(2);
  }
  // KIT-T1979: an upgrade does not restore an input binding a game decision names; the pin-restore ignore key lifts it.
  const moving = changed.filter((f) => links.has(f) && !pathExcluded(root, 'pin-restore', f));
  const absorbed = moving.length ? changed.filter((f) => !links.has(f) && !pathExcluded(root, 'pin-restore', f)) : [];
  const restored = pinRestoreProblems({ root, pins: moving, files: absorbed, message: cited, fromWorktree });
  if (restored.length) {
    process.stderr.write(pinRestoreMessage(restored, excludeFooter('pin-restore')));
    process.exit(2);
  }
} catch (e) {
  await fault('submodule-pin', e);
}

// KIT-T706: a source file a shell call wrote by hand (hooks/hand-write-detect.mjs) stays out of a commit
// until Edit or Write re-saves it; the source-shell-write ignore key lifts it.
try {
  const handWritten = pendingHandWrites(root, p.session_id, changed).filter((f) => !pathExcluded(root, 'source-shell-write', f));
  if (handWritten.length) {
    const kinds = holdKinds(root, p.session_id, handWritten);
    const allShell = [...kinds.values()].every((kind) => kind === 'shell');
    process.stderr.write(
      [
        '',
        `BLOCKED: ${handWritten.length} path(s) in this commit ${allShell ? 'were written by a shell call, not Edit or Write' : 'are held: changed outside Edit and Write'} (KIT-T706).`,
        '',
        ...handWritten.slice(0, MAX_FOREIGN).map((f) => `  ${f}${HOLD_NOTES[kinds.get(f)]}`),
        ...(handWritten.length > MAX_FOREIGN ? [`  +${handWritten.length - MAX_FOREIGN} more`] : []),
        '',
        'Edit and Write run the pre-write checks (file length, comment prose, literals) that a shell write skips.',
        ...holdRemedy({ codex: [...kinds.values()].includes('codex') }),
        '',
      ].join('\n') + excludeFooter('source-shell-write'),
    );
    process.exit(2);
  }
} catch (e) {
  await fault('hand-write', e);
}

// KIT-T2247: a file whose pre-write was ended at its time limit is judged now, on the lines this commit adds to it.
try {
  const unchecked = uncheckedRefusal({ root, paths: changed, fromWorktree });
  if (unchecked) {
    process.stderr.write(unchecked);
    process.exit(2);
  }
} catch (e) {
  await fault('unchecked-write', e);
}

// KIT-T1912: `[staged-patch: <patch>]` names the hunks a bare commit takes; an index that differs from the patch refuses.
const stagedPatch = stagedPatchVerdict({ root, cited, command, shell, cwd: targetDir, mode: spec.mode });
if (stagedPatch && !stagedPatch.ok) {
  process.stderr.write(['', `BLOCKED: [staged-patch] refused, ${stagedPatch.why} (KIT-T1912).`, '', ...STAGED_PATCH_ROUTE, ''].join('\n') + excludeFooter('commit-foreign'));
  process.exit(2);
}
const foreignIntended = COMMIT_FOREIGN_ESCAPE.test(cited) || Boolean(stagedPatch);

// KIT-T407: block a commit carrying source this SESSION never wrote — a directory-wide `git add`
// sweeping another session's WIP (596d1fc). Judged only when the session has a writes ledger
// (hooks/turn-writes.mjs); `[commit-foreign: <reason>]` or the commit-foreign ignore key lifts it.
if (!foreignIntended) {
  try {
    const judged = spec.mode === 'tree' ? uniq(lines(git(['-C', root, 'diff', '--cached', '--name-only']))) : changed;
    const kit = isKitCheckout(root);
    const holders = kit ? overlappingHolders({ tree: root, session: p.session_id, agent: subagentId(p), paths: judged }) : [];
    // Build output (target/, node_modules/, dist/, build/) is a tool's, never another writer's work (KIT-T1392).
    const foreign = (kit ? holders.flatMap((h) => h.files) : foreignPaths(root, judged, p.session_id)).filter((f) => !pathExcluded(root, 'commit-foreign', f) && !isGeneratedPath(f));
    if (foreign.length) {
      const shown = foreign.slice(0, MAX_FOREIGN);
      process.stderr.write(
        [
          '',
          kit ? `BLOCKED: ${foreign.length} path(s) in this commit have uncommitted changes from another live session (KIT-D155).` : `BLOCKED: ${foreign.length} path(s) in this commit were not written by this session (KIT-T407).`,
          '',
          ...(kit ? overlapLines(holders) : shown.map((f) => `  ${f}`)),
          ...(foreign.length > shown.length && !kit ? [`  +${foreign.length - shown.length} more`] : []),
          '',
          "Another session's work is in this tree; a directory-wide add would publish it under your message.",
          'Stage and commit only your own files by explicit path:',
          '  git add -- <your files>   &&   git commit -m "<msg>" -- <your files>',
          'Foreign paths intended (e.g. a resumed session finishing earlier work): add [commit-foreign: <reason>] to the message.',
          ...STAGED_PATCH_ROUTE,
          '',
        ].join('\n') + excludeFooter('commit-foreign'),
      );
      process.exit(2);
    }
  } catch (e) {
    await fault('foreign-path', e);
  }
}

// KIT-T1256: the agents of one session share a session id and one index; a path another live writer holds uncommitted work in
// stays out of this commit (lib/commit-agent-claims.mjs). `[commit-foreign: <reason>]` or the commit-foreign ignore key lifts it.
if (p.session_id && !foreignIntended) {
  try {
    const found = foreignClaims({ tree: root, session: p.session_id, agent: subagentId(p), paths: changed }).filter((f) => !pathExcluded(root, 'commit-foreign', f.rel));
    if (found.length) {
      process.stderr.write(foreignClaimMessage({ found, paths: changed, messageArg: messageFile ? `-F "${messageFile}"` : '-m "<message>"', footer: excludeFooter('commit-foreign') }));
      process.exit(2);
    }
  } catch (e) {
    await fault('other-writer-claim', e);
  }
}

// KIT-T1717: a commit that takes the whole index (bare, -a, unread) carries every staged path, a `git rm` deletion another
// writer staged included (no write claim): with another writer live, a staged path this writer neither claims nor adds in
// this command stays out. Same escape and ignore key as above.
if (p.session_id && spec.mode !== 'paths' && !foreignIntended) {
  try {
    const staged = uniq(lines(git(['-C', root, 'diff', '--cached', '--name-only']))).filter((f) => !overlaps(adds, [f]) && !pathExcluded(root, 'commit-foreign', f) && !isGeneratedPath(f));
    const found = unclaimedStaged({ tree: root, session: p.session_id, agent: subagentId(p), paths: staged });
    if (found.length) {
      process.stderr.write(unclaimedStagedMessage({ found, staged, messageArg: messageFile ? `-F "${messageFile}"` : '-m "<message>"', footer: excludeFooter('commit-foreign') }));
      process.exit(2);
    }
  } catch (e) {
    await fault('unclaimed-staged', e);
  }
}

// KIT-T106: a bare `git commit` commits the WHOLE index, including anything staged outside this
// turn's work — that is how a perf commit swept in the maintainer's separately-staged deletions.
// WARN (not block): staged-by-maintainer can be intended; naming the foreign paths is the point.
if (spec.mode === 'staged') {
  const authored = turnWrites(root, turnStartMs(root));
  const foreign = changed.filter((f) => !authored.has(f));
  if (foreign.length && authored.size) {
    const shown = foreign.slice(0, MAX_FOREIGN);
    process.stderr.write(
      [
        '',
        `⚠ bare \`git commit\` — ${foreign.length} staged path(s) this turn did NOT write:`,
        '',
        ...shown.map((f) => `  ${f}`),
        ...(foreign.length > shown.length ? [`  +${foreign.length - shown.length} more`] : []),
        '',
        'They will ride along under this commit message. If that is not intended, commit a pathspec:',
        '  git commit -m "<msg>" -- <the files this turn changed>',
        '',
      ].join('\n'),
    );
  }
}

// DOC TREE (KIT-T284, KIT-T1916, KIT-T1917): in a repo that adopted docs/TREE.md, adding/moving/renaming/deleting
// source files must move the header docs + generated index in the same commit, a doc must stay linked from
// its parent, and a changed crate surface must move its header doc. Fail-open.
try {
  const { structuralPaths, docTreeCommitViolation, docReflectionViolation } = await import('../lib/doc-tree-gates.mjs');
  const structural = structuralPaths(root, spec.mode, git).filter((f) => !pathExcluded(root, 'doc-tree', f));
  const violation = docTreeCommitViolation(root, changed, structural)
    || docReflectionViolation(root, changed, spec.mode, git, (f) => pathExcluded(root, 'doc-tree', f));
  if (violation) {
    process.stderr.write(`\nBLOCKED: ${violation}\n` + excludeFooter('doc-tree'));
    process.exit(2);
  }
} catch (e) {
  await fault('doc-tree', e);
}

// KIT-T2025: new public Rust functionality in a crate that keeps a test map needs a covering test in that map;
// `[no-test: <reason>]` or the crate-test-coverage ignore key lifts it. Fail-open on a scan error.
try {
  const { crateCoverageViolation } = await import('./lib/crate-coverage.mjs');
  const uncovered = crateCoverageViolation({ root, changed, mode: spec.mode, git, message: cited, isExcluded: (f) => pathExcluded(root, 'crate-test-coverage', f) });
  if (uncovered) {
    process.stderr.write(`\nBLOCKED: ${uncovered}\n` + excludeFooter('crate-test-coverage'));
    process.exit(2);
  }
} catch (e) {
  await fault('crate-test-coverage', e);
}

// ID integrity: if this commit touches the markdown stores, refuse it when the
// stores hold a duplicate id or a frontmatter/filename mismatch. This runs BEFORE
// the plan-of-record early-allow below so touching a ticket can't bypass it. The
// centralized layout (.ai is a junction into the data repo) is guarded separately
// by sync-data; here `root`'s own .ai is scanned. Fail open on any scan error.
if (changed.some((f) => /(^|\/)(?:\.ai\/)?(?:tickets|decisions|notes|questions)\/[^/]+\.md$/.test(f))) {
  try {
    // dynamic so a broken scripts/ tree degrades to fail-open instead of an import-time crash (KIT-T055)
    const { checkIds } = await import('../../scripts/id-utils.mjs');
    const { duplicates, mismatches } = checkIds(root);
    if (duplicates.length || mismatches.length) {
      const lines = ['', 'BLOCKED: .ai id integrity check failed.', ''];
      for (const d of duplicates) lines.push(`  DUPLICATE ${d.id}: ${d.files.join('  ·  ')}`);
      for (const m of mismatches) lines.push(`  MISMATCH ${m.file}: id '${m.fmId}' != filename '${m.fileId}'`);
      // KIT-T170: one hint per FAILURE MODE — a mismatch is a rename, not a re-key.
      lines.push('');
      if (duplicates.length) lines.push('  DUPLICATE -> re-key one of the files: node <kit>/scripts/next-id.mjs <store>');
      if (mismatches.length) lines.push("  MISMATCH  -> make the id and the filename agree: rename the file to <id>-<slug>.md, or set frontmatter `id:` to the filename's id. Canon is <KEY>-D###-slug.md (KIT-D011).");
      lines.push('', 'Fix the flagged file(s) then commit.', '');
      process.stderr.write(lines.join('\n'));
      process.exit(2);
    }
  } catch (e) {
    await fault('id-integrity', e);
  }
}

// DIRECTIVE ENFORCEMENT (KIT-T554): a decision marked `directive: true` names the tests that keep it
// true (`enforced_by:`), and those files must exist. Fail-open on any read/parse error.
try {
  const { decisionPaths, directiveProblem } = await import('./lib/directive.mjs');
  const offenders = decisionPaths(changed)
    .filter((f) => !pathExcluded(root, 'directive-enforced', f) && existsSync(join(root, f)))
    .map((f) => ({ f, why: directiveProblem(root, readFileSync(join(root, f), 'utf8')) }))
    .filter((o) => o.why);
  if (offenders.length) {
    const lines = ['', 'BLOCKED: a directive decision is not enforced by a test (KIT-T554).', ''];
    for (const o of offenders) lines.push(`  ${o.f}: ${o.why}`);
    lines.push('', 'A rule the maintainer states stays true only while a test fails when it is broken.', 'Add `enforced_by:` (a list of existing test paths) to the decision, or drop `directive: true`.', '');
    process.stderr.write(lines.join('\n') + excludeFooter('directive-enforced'));
    process.exit(2);
  }
} catch (e) {
  await fault('directive-enforced', e);
}

// EVIDENCE FLOOR (KIT-T061): a ticket reaching its CLOSING transition must cite test evidence
// (a test path / suite-run reference / commit sha) OR carry an explicit [no-test: reason]. The
// closing transition follows config.uat (KIT-D034): doing→done where uat resolves `none`,
// doing→review where `required`. Runs BEFORE the plan-of-record early-allow below, so the act
// of touching the ticket can't bypass its own floor. A "transition" = the staged status equals
// the closing state while HEAD's did not (so re-touching an already-closed ticket never blocks).
// Fail-open on any read/parse error per the HOOK CONTRACT.
const ticketChanges = changed.filter(
  (f) => /(^|\/)\.ai\/tickets\/(?:archive\/)?[^/]+\.md$/.test(f) && !/(^|\/)(?:_TEMPLATE|INDEX)\.md$/.test(f),
);
if (ticketChanges.length) {
  try {
    const { evidenceFloor, readConfig } = await import('../../scripts/t.mjs');
    const uatDefault = readConfig(root).uatDefault;
    const statusOf = (text) => {
      const fm = (text.match(/^---\n([\s\S]*?)\n---/) || [, ''])[1];
      const m = fm.match(/^status:[ \t]*(.*)$/m);
      return m ? m[1].trim().replace(/^["']|["']$/g, '') : '';
    };
    const offenders = [];
    for (const f of ticketChanges) {
      const abs = join(root, f);
      if (!existsSync(abs)) continue; // a delete (e.g. the rename SOURCE of an archive move)
      const text = readFileSync(abs, 'utf8');
      const floor = evidenceFloor(text, uatDefault);
      if (!floor.needsEvidence) continue; // not at the closing state, or evidence/escape present
      const head = git(['-C', root, 'show', `HEAD:${f}`]);
      if (head && statusOf(head) === floor.closing) continue; // already closed in HEAD — not new
      const id = (text.match(/^id:[ \t]*(.*)$/m) || [, f])[1].trim();
      offenders.push({ id, closing: floor.closing });
    }
    if (offenders.length) {
      const lines = ['', 'BLOCKED: a ticket reached its closing transition without test evidence (KIT-T061).', ''];
      for (const o of offenders) lines.push(`  ${o.id} → ${o.closing}, but its Notes/History cite no test artifact.`);
      lines.push(
        '',
        'UAT needs a floor: a closing transition must be test-backed, not self-asserted.',
        'Add ONE to the ticket (then re-commit):',
        '  - a test path (e.g. scripts/foo.test.mjs) or suite-run reference (npm test, "N passed"),',
        '  - the test/fixing commit sha, or',
        '  - an explicit escape:  [no-test: <reason>]',
        '',
      );
      process.stderr.write(lines.join('\n'));
      process.exit(2);
    }
  } catch (e) {
    await fault('evidence-floor', e);
  }
}

// Does the change actually touch code? (docs/config-only commits are fine)
// KIT-T051: a code file path excluded from `commit-log` doesn't count toward the
// citation requirement — so a generated/vendored tree can be committed uncited.
const touchesCode = changed.some(
  (f) => CODE.has((f.split('.').pop() || '').toLowerCase()) && !pathExcluded(root, 'commit-log', f),
);

// KIT-T799: a code commit's cited key must belong to this repo's store or a submodule it touches.
// Judged before the plan-of-record early-allow: a foreign key alone blocks even beside a ticket edit.
const foreignCite = touchesCode && !/\[no-log/.test(cited) ? foreignCiteProblem(root, changed, cited) : null;
if (foreignCite) {
  const expected = foreignCite.expected.map((k) => `${k}-T###`).join(' / ');
  process.stderr.write(
    ['', `BLOCKED: this commit cites ${foreignCite.cited.join(', ')}, a key outside this repo's store (KIT-T799).`, '',
      `Cite a ${expected} item in the message, or include '[no-log: <reason>]'.`, ''].join('\n') +
      excludeFooter('commit-log'),
  );
  process.exit(2);
}

// Plan-of-record part of the change? A root/legacy ROADMAP|DECISIONS.md, or any of the
// atomic .ai/ stores (tickets/decisions/questions/notes/inbox — D-009).
if (changed.some((f) => /(^|\/)(ROADMAP|DECISIONS)\.md$/i.test(f) || /\.ai\/(tickets|decisions|questions|notes|inbox)\//.test(f))) {
  process.exit(0);
}
// Commit cites a logged item, or explicitly overrides? Scheme <KEY>-<TYPE><NUM> (HOD-T045,
// KIT-D010) via the shared atom (KIT-T059) · or [no-log:].
if (new RegExp(String.raw`\b${ID_CITE_SRC}\b|\[no-log`).test(cited)) process.exit(0);
if (!touchesCode) process.exit(0);

const blockedLine = centralized
  ? 'BLOCKED: code commit with no ticket citation (workflow data is centralized — KIT-D008).'
  : 'BLOCKED: this commit changes code but does not touch the plan-of-record.';
const options = centralized
  ? [
      "  - cite the ticket in the message (e.g. 'implements HOD-T045' / 'KIT-T007'), or",
      "  - if genuinely not trackable work, include '[no-log: <reason>]'.",
    ]
  : [
      '  - update the plan-of-record (ROADMAP / a .ai/ticket) in this commit, or',
      '  - record a decision in DECISIONS, or',
      "  - cite the item in the message (e.g. 'implements HOD-T041' / 'KIT-T007'), or",
      "  - if genuinely not trackable work, include '[no-log: <reason>]'.",
    ];
const unread = unreadableMessageFile(command, targetDir, shell);
const unreadLines = unread
  ? [`The -F file ${unread} could not be read, so its message was not judged: it is missing, or its path is built from a`, 'variable the gate cannot resolve. Name the file by a literal path, or cite the ticket in the command text.', '']
  : [];
process.stderr.write(
  ['', blockedLine, '', ...unreadLines, 'Before committing, do ONE of:', ...options, '', 'Unlogged work is lost across sessions. This gate is the enforcement, not memory.', ''].join('\n') +
    excludeFooter('commit-log'),
);
process.exit(2);
