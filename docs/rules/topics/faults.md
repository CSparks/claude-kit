# Hook blocks, kit bugs and process failures
before: A hook block, kit bug, red test or process failure

## fix-every-fault
A process failure is the workflow breaking (building what already exists, losing or contradicting a fact in the
durable record); a kit bug is any misbehaviour of the kit (q cannot answer, a hook crashes or misfires, a gate false
positive or miss) and a kit feature is anything the work needs from it. Same response every time, unprompted, no
bill of work first: (1) STOP the work resting on the lost fact; (2) capture it in the claude-kit store (`cap bug …` /
`cap feature …` with `--project claude-kit`, `q fts` first) naming the ROOT CAUSE, not the symptom; (3) DISPATCH an agent the same
turn to fix the cause or build the prevention — "Every process failure needs to be followed
up by dispatching an agent to attempt to fix/prevent future failures" (KIT-D168); a capture alone closes nothing and the
Stop gate `process-failure-dispatch` blocks once on a capture with no dispatch; (4) keep the trigger codified here.

## triage-a-block
- **Triage every block: process failure, kit bug, known kit bug with the fix in progress, or gate too strict? (KIT-D154,
  KIT-D190).** Say which in the next reply, before anything else; ticket and dispatch as in the section above, a process
  failure in the claude-kit store by default (KIT-D191). A refusal that already stopped the act (a
  shell read or tree search refused before it ran) is counted in the reply and files no ticket and orders no dispatch; a
  failure that reached Chris still gets a ticket and a fix agent (KIT-T1894). Gate too strict (the block stopped reasonable
  work): satisfy it as written and record it with `gate-strictness mark <check-id> stopped "<what it stopped>"`; checks that
  repeatedly stop reasonable work surface in `gate-strictness report` as loosen candidates, and loosening goes to Chris first.

## never-loosen
Hooks are portable Node gates from claude-kit; each no-ops unless the repo has `.ai/` and is inert under a registry
`excluded` root (`q`/`cap`/`t` refuse there — do not route around it). In full: `hooks/README.md`.
- **Never bypass a hook; never loosen one without explicit approval.** A block gets a root-cause fix and is satisfied
  as written; read `q gates agent` / `q gates question` before the first gated call (KIT-D147, KIT-D148).
- Enforcement is hooks, not judgment. A block gets a root-cause fix, never a
  weakened check.

## exclusion-reasons
- Exclusions are per-check, per-path, with a stated reason; on an apparent false positive STOP and discuss before adding one.
  Surface a hook's warning in the next response.

## write-protocol-down
When a gate blocks because a protocol was not followed, the session that hit it writes that
protocol into its topic here (or the owning command/skill) the same turn. A protocol that lives only
in a block message or a decision file is a defect (KIT-D146).

## ground-first
Ground before you propose: query the store, code graph and manifest and assume it exists until checked; before
anchoring a port, enumerate every candidate implementation and pick the reference on evidence.

## red-test
A red test in a hand-back or capture is a fault, not a note: dispatch a fix agent per failure group the same turn, or say the fix
agent already runs; the Stop gate `red-test-dispatch` blocks once on a reply or capture naming failing tests with no dispatch (KIT-T1484).

## open-faults
While known faults are open, keep an agent on them; a status answer or a relayed report never ends the turn idle: the Stop gate
`open-fault-dispatch` blocks once on a reply naming open faults with no live agent and no questionnaire (KIT-T1611, RDG-D194).

## one-kit-agent
ONE standing kit agent (a writer in the claude-kit checkout, reused warm) takes kit fixes whole (diagnosis, fix, tests,
publish); the orchestrator does no inline kit diagnosis: it files, dispatches and relays the runtime sha. Orient lists
open kit tickets as OPEN notices: dispatch each now.
