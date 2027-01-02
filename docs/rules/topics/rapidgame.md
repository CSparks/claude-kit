# A project that uses RapidGame
before: Work in a project that uses RapidGame

## framework-pin
- **Every session in a rapid-game project starts by pulling and pinning the framework's
  latest main (KIT-D141)** — merge any local framework changes, resolve conflicts as normal
  merge work and RAISE every conflict or breaking change to the maintainer. Absorb breaking
  changes; never stay on an old pin to dodge one.

## framework-sync
- **Sync through the session, not only at its start (KIT-D215)** — every agent in a rapid-game project, subagents included, pushes, pulls and pins the framework frequently while it works, at every framework commit and task boundary, so nothing sits and conflicts stay small.

## common-problems
The framework's own contract is `frameworks/rapid-game.md`.
