---
description: Batch pending decisions into an AskUserQuestion questionnaire and record each answer to the decisions store
argument-hint: "[doc-path | questions | all]  (optional; default: research docs + .ai/questions)"
---
Resolve the maintainer's PENDING decisions as a structured questionnaire — never as prose
(KIT-T005). No-op if the repo has no `.ai/`.

1. **Collect** open decision points from:
   - a research/design doc's "Decisions needed" / "Open decisions" / "Open scope" section —
     if a doc path is given as the arg, scope to it; otherwise scan `docs/research/*` for such
     sections (e.g. the A–D forks pattern),
   - `.ai/questions/` items routed for the maintainer (`answerable_by: user` — a legacy personal
     alias in older data is read as the same, including any `/drain` deferred here as user-only),
   - any `.ai/decisions/` file marked pending/unresolved.
   Dedupe; skip anything already decided. A question file showing `ASKED: <other session> <date>`
   (`q show <id>`) inside the last 7 days with no Resolution was put to the maintainer by another
   live session: read that session's answer instead of asking again (the `reask-gate` hook blocks
   the re-ask; `[re-ask: <reason>]` in the question text overrides it).
2. **Summary first, then the questionnaire (KIT-D153).** Write a plain summary (what is being
   decided, what each option does and costs, your recommendation) as reply text in the
   same message, directly above the call, then send AskUserQuestion. The summary never goes inside the
   questionnaire (RDG-D145), yet the dialog makes sense alone (KIT-D182): each question line names what is
   being decided in plain words and each option description says what it does on a real example; the
   `question-standalone` gate refuses a dialog that does not (dry run: `q gates question --draft`). No labels
   or sentence shapes are required. A PostToolUse audit checks that a summary came first; a missing or
   thin one is filed as a process failure and you re-ask. Claude Code can store the prose above a tool
   call as a short narration rewrite whatever you meant (KIT-T1747); that is filed too, and you restate
   the whole summary in the turn's closing reply (no tool call, stored whole) and say whether the answer holds.
3. **Present** via the **AskUserQuestion** tool — one question per decision, concrete options
   from the source. **Every question MUST carry a recommendation**: the recommended option goes
   FIRST and its **label is prefixed `(Recommended)`** (front of the label — e.g.
   `"(Recommended) Resume X"` — not the description, or it isn't seen). Batch up to the tool's
   per-call limit (4); loop for the rest. Never dump decisions as prose.
   The `reask-gate` hook stamps `(asked) <this session>` on every open question file the
   questionnaire restates as it fires; keep the question text the file's own wording (plain words,
   no ids). `t ask <id> --session <name>` stamps one by hand for an out-of-band ask.
4. **Record** each answer as an atomic file in `.ai/decisions/`. Allocate the id with the
   next-ID allocator — `node <claude-kit>/scripts/next-id.mjs decisions` (or
   `$CLAUDE_PLUGIN_ROOT/scripts/next-id.mjs`); NEVER hand-pick one. Capture: the decision, the
   chosen option, the why, the source doc/question, and the date. Honor an "Other"/free-text
   answer verbatim. For a `.ai/questions/` source, write the answer the same turn:
   `t resolve <Q-id> "<answer>"` (Resolution line + `status: resolved`).
   A ruling the maintainer gave in conversation that rests as an inbox note (`RULING CAPTURED`,
   KIT-T938) is recorded with `t decide --file <draft.md> --from <inbox id>`: the decision is
   written and the note leaves the inbox in one step. A ruling that states a tooling or process rule also
   goes into the kit's rule register the same turn, looked up or shown with its work by default (`q rules kit`; `t decide`
   prints the step, KIT-T1463, KIT-D255).
5. **Receipt** per `config.receipts` — one line per recorded decision (e.g.
   `→ HOD-D007 recorded (chose B)`).
6. Leave the source doc's recommendation text intact; **never edit ROADMAP**. If an answer
   contradicts the doc's recommendation, record the answer verbatim and note the divergence.
