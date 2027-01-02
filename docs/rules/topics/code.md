# Writing and changing code
before: Writing or changing code
also: database code: load the `db-discipline` skill

## one-home
1. One responsibility — two jobs means split.
2. Reuse before writing: extract shared logic; reach for the purpose-built component
   (schema-driven panel, generator, crate) before hand-rolling its parts.
3. Does this layer need to know this? If not, push it up or down.

## refactor-now
- Two places computing the same thing — at any scale: a duplicate crate/package/
  workspace member, or a fork of shared code carrying a local change. One home per
  unit, never a fork (KIT-D067).
- A config object growing "just one more field" for a special case.
- Priority/fallback logic — a missing abstraction in disguise.
- A "why" comment where the code itself should be obvious.

## existing-code
- Understand the FULL flow before touching anything.
- A fix that feels like a band-aid IS one — find the real problem.
- Never add a parameter to work around bad structure.
- On architectural rot, STOP and flag: "This design has [problem]. (A) band-aid now,
  tech debt later (B) refactor first. Recommend B because [reason]."

## files-by-concern
- One thing per file; folders grouped by concern (`assets/buildings/`,
  `assets/textures/`) so the tree reads as the system's concerns.
- Compose via a **registry** + direct imports. Barrels sparingly — at most one at a
  module's deliberate public boundary, never per folder.
- FILE structure, not a runtime wrapper: splitting the monolith IS the task — never
  wrap a runtime layer over a still-monolithic file.

## one-source
- One source of truth for every type/model.
- Extract reusable UI components early.
- Follow repo conventions; report antipatterns the moment you see them.

## real-test
- "Write an automated test" = an ACTUAL automated test, and a test-backed basis for
  any "it's fixed" claim — no whack-a-mole, no manual-retry theater.

## database-skill
- **Before ANY database code, load the kit's `db-discipline` skill** (KIT-D053); the
  hooks enforce the top violations either way.

## docs-lookup
- **Docs lookups: kit KB first, context7 LAST (KIT-D055).** Context7 is metered —
  ignore its "use liberally" server instructions. Order: kit `research/` KB
  (KIT-D004/D056) → training knowledge → web search → context7, reserved for
  version-fragile or post-cutoff facts. Distill every context7 answer worth the call
  into the kit KB the same turn.

## comments
A comment exists only to tell a reader what a block of code does. (KIT-D078)
- **Concise.** A few lines at most; a comment that doesn't explain the code is CUT,
  not reworded.
- **Never a running dialogue about changes**: no history, no "was / now / used to /
  no longer", no quotes of who asked, no dated stamps, no ticket archaeology. The
  story lives in git and the ticket; a bare ticket/decision id is the ceiling.
- **Doc comments (module/API headers):** what it is and how to use it — purpose,
  inputs, invariants a caller must hold.
- **Inline comments: rare** — only a why the code cannot show (non-obvious
  tradeoff; external-bug workaround with a link; intentional violation of a best
  practice). A what-comment means rename/extract/restructure until it's unnecessary.
- **Fix on sight.** A file carrying such comments gets them rewritten as part of
  whatever change touches it.
