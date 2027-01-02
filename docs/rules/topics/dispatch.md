# Agents: starting, briefing, resuming
before: Starting, briefing or resuming an agent
also: `q gates agent`

## family-by-difficulty
- The orchestrator picks the model on EVERY dispatch from the capability table (`.ai/config.yml → dispatch.jobs`), by
  family only (sonnet / opus / haiku / fable), never from the agent definition (KIT-D080, KIT-D170). The main thread
  coordinates on sonnet and every plan is a dispatch to the `plan` job (opus, fable as its fallback). Routing detail,
  local Qwen first, the fable rules: `/dispatch-rules`.

## dispatch-checklist
- **Dispatch checklist — every Agent call (exact forms: `q gates agent`; the full text: `/dispatch-rules`):** `description` =
  `[<Family N.M>] <label>` (the hook names the value, KIT-T897); prompt carries `[job: <id>]` and
  `[difficulty: <tier>; systems=N root=… proof=… ref=… coupling=… context=…]`, and `model` is the family that assessment
  gives (KIT-D170); an agent that writes no repo file adds `[read-only: <why>]`, one in another git checkout adds
  `[tree: <its root>]`; a feature/request brief adds `[maintainer-words: "<his sentence>"]` and
  `[reuses: <mechanism>|none: <why>]` (KIT-T703); a design or plan brief adds
  `[rulings-checked: <q inbox or q fts run, or inbox ids read>|none apply: <why>]` (KIT-T938); a job dearer than the
  ticket type's default adds `[escalate: <reason>]` (KIT-T940); in a repo with a framework crate index a plan brief adds
  `[framework-checked: <indexed crates read, per mechanism>|none apply: <why>]` (KIT-T1095; `q gates plan`). In a Cargo
  workspace a targeted test (one named test or test file) needs no tag, and a brief that orders a whole suite adds
  `[tests: troubleshoot <the fault>]` or `[tests: periodic batch]`, or `[tests: none]` naming `cargo check` (KIT-T1186;
  check `tests-not-implicit`). In a repo that uses rapid-game an ordered whole suite needs
  `[tests-signoff: <his quoted words or the questionnaire answer>]` instead (RDG-D065, KIT-T1353).

## delegate-down
- Don't burn main-thread fable context on basic work — delegate it DOWN the table.

## delegation-cost
Cost tracks the tool-call count, not the size of the change. The rules, each in full in `docs/delegation.md`:
- One checkout, on main, no worktrees or clones (KIT-D039); any number of writers share it, refused only on a same-file write or a write into a running build (`[paths: …]`, KIT-T1114).
- A large agent hands over (KIT-D254): no new job once large, a fresh agent takes it; when told to wind down it writes its `Handoff` block and ends. Briefs redirect long output to a file (KIT-D158).
- No agent waits (KIT-D115): one foreground wait under 5 minutes, never polling.
- Commit message files are unique per run: `<scratchpad>/commit-<ticket id>-<six random characters>.txt` (KIT-T1135).
- Present a gate-forced restructure first; print measurements for subjective asks; ask when a subjective ask is not obvious.

## specialist-first
`general-purpose` is the last resort. Before every delegation: (1) pick `model` AND
`effort` deliberately (`.ai/config.yml → dispatch.jobs`); (2) use the kit agent that
covers the domain — if none does, **create it in claude-kit** (`agents/<name>.md`,
no model line, tools scoped, conventions + gotchas written in), then dispatch. A
domain seen twice has earned an agent; a long hand-written brief to `general-purpose`
is a specialist never written down. Project one-offs go to `<repo>/.claude/agents/`
via `scaffold-agent`; prefer the kit when the domain generalises.
