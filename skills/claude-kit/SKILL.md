---
name: claude-kit
description: The kit's workflow, hooks and tooling; project setup.
full_description: Manage work and tooling through the claude-kit repo — the canonical, cross-machine source of truth for the Claude Code and Codex workflow (.ai/ capture→triage→work→drain→flush), enforcement hooks, and shared commands, agents, and skills. Use when setting up a project, driving the backlog, or maintaining reusable workflow tooling.
---

# claude-kit — managing work and tooling

claude-kit is the **single source of truth** for everything reusable across
projects. Author tooling here; machines and projects consume it. Never maintain
the same thing in two places.

## What lives where
- **`project-template/.ai/`** → scaffolded into a repo by `init-project`. The
  per-project state carrier (config, `inbox/`, ROADMAP, `tickets/`, `questions/`,
  `decisions/`, SESSION) that travels in git — the only reliable cross-machine handoff.
- **`user-config/`** → the per-machine layer (`statusline.sh`,
  `settings.recommended.json`, `CLAUDE.global.md`), composed into `~/.claude` by
  `bootstrap.mjs` (the plugin ships the commands/hooks/skills/agents).
- **`hooks/`** → portable **Node** enforcement hooks, installed globally but
  **opt-in-aware** (no-op unless a repo has `.ai/`). Never bash (OS-shell strings
  aren't portable; they broke on Windows).
- **`agents/`**, **`skills/`** → the shared library of **non-proprietary** generic
  roles and skills. Claude consumes the native agent files; Codex consumes their
  skill adapters from `skills/`.
- **`research/`** → the cross-project knowledgebase (KIT-D004/D056): generic findings,
  library docs, context7 distillations — indexed in its README; reference, not installed.
- **`docs/research/`** → the kit's OWN design docs (ticket-flavored) — not the KB.

## The boundary (non-negotiable — this repo is public + MIT)
Only **non-proprietary** content goes in. Product strategy, commercial scope, and
private/unlicensed dependencies stay in the **private overlay** (a private repo or
gitignored `~/.claude/private/`) that `bootstrap.mjs` composes. Secrets must not
reach MIT by construction — when unsure, it stays out.

## Driving a project (the workflow)
- **Capture** ideas/bugs/questions via `cap` (lands in `.ai/inbox/`, one file per
  item — fast, no interruption).
- **Interject while working** → classify against `.ai/config.yml`, route, one-line
  receipt, keep going. Block only when `config.yml` says so or the user says stop.
- **Triage** (`/triage` in Claude, `$triage` in Codex) drains `inbox/` →
  `tickets/`/`questions/`/`decisions/`.
  **Work** a ticket (`/work T-NNN` or `$work T-NNN`): restate acceptance criteria, confirm scope,
  execute, tick boxes, set `review` (or `done` when `config.uat: none`). **Drain**
  (`/drain` or `$drain`) the next item between tickets automatically. **Standup**
  (`/standup` or `$standup`) gives a glance; **decide** (`/decide` or `$decide`)
  batches pending decisions. **Flush** (`/flush` or `$flush`) to `.ai/SESSION.md`
  before any compact/clear.
- **Anti-amnesia:** the on-disk `.ai/` + git are authoritative over chat/memory.
  Recreate context from them; never assert history you can't cite. Settled
  `decisions/` stay settled — cite, don't re-debate.

## Setting up / maintaining
- New machine, Claude: install the plugin (`/plugin marketplace add CSparks/claude-kit`
  → `/plugin install claude-kit@claude-kit` → `/reload-plugins`), then run
  `node bootstrap.mjs` for the Claude-only global contract, overlay, and statusline.
- New machine, Codex: add the same repository as a plugin marketplace, install
  `claude-kit@claude-kit`, start a new session, and review the bundled hooks with
  `/hooks`. Codex auto-discovers `.codex-plugin/plugin.json` and `hooks/hooks.json`.
- New project: `node <kit>/scripts/init-project.mjs --here` inside the repo, commit `.ai/`.
- Add a reusable tool: author it **here** (`hooks/`, `agents/`, `skills/`,
  `commands/`, or `research/`), index it; the plugin ships it on the next
  version bump + consumer update. A recurring fix to an agent/hook is a bug to
  fix **at the source**, not per-session.
- Update everywhere: `git pull` the kit; bump `plugin.json` `version`; consumers
  run `claude plugin marketplace update claude-kit` → `claude plugin update
  claude-kit@claude-kit` → `/reload-plugins`. Re-run `node bootstrap.mjs` only if
  the CLAUDE.md or overlay composition changed.
