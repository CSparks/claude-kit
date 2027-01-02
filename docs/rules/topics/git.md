# Commits, pushes and merges
before: A commit, push or merge

## stay-on-main
- **Trunk-based: work on `main`, in the ONE checkout — always (KIT-D039).** No feature
  branches, worktrees, clones or second directories unless the maintainer explicitly
  asks for one. Never silently park work anywhere but main.
- **Never flip the branch in place** — stay on main. The branch-guard hook (KIT-T082)
  hard-blocks.

## cite-ticket
- **Reference the work item in every commit** (`implements T-007` / `D-006`);
  gate-enforced for code commits.

## git-with-care
- **Git work in the maintainer's checkout is routine (KIT-D140)** — conflicts, restoring
  drift, stash, reset. Be careful and never lose code: save work first (stash or patch)
  and say where. Never refuse a git operation because the checkout is "live".

## draft-and-publish
- **Local = draft** (messy WIP OK). **PR/main = publish** (clean, logical,
  buildable).

## upstream-policy
- **Upstream contributions to repos we don't own:** read the target's contribution + AI
  policy first; where AI authorship is banned, the maintainer authors it (KIT-T395;
  upstream-gate hook blocks `gh pr|issue create|comment` and `git push` until
  `[upstream-policy-read: <url>; ai-allowed: yes|no]`).

## commit-and-push
- **Commit AND push at every task boundary** — the pushed remote is the rewind point.
- **Never seek sign-off for a routine commit/push** — commit, push, report done.
- Commit every 60–90 minutes / natural breaks; end each day with a commit (WIP OK).
  Clean rough local messages before pushing a shared branch.
