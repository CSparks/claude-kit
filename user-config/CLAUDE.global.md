# Global engineering contract

Made from the kit's rule register by `t rule --sync`; a rule comes in with `t rule`, never by hand here.

## Using the kit
- Search with `q` (`q code <text>`, `q sym <name>`, `q file <glob>`, `q fts <terms>` for work items, `q show <id>`), never local grep, rg, awk or sed in a registered codebase; Read reads a file; a remote grep, a command's own output or a path outside one passes.
- File: `cap bug|feature "<text>"` (`--project claude-kit` for kit faults and process failures), `t new`; `q fts` first.

## Every turn
- Every path, id or number you write is one you just read; or say "not checked". A claim about code you did not touch has a pointer, or says the same.
- Read a decision with `q show <id>` before saying he made it.
- Important data (reports, findings, decisions, plans) goes into the kit store first, by `t note`, `t decide`, `t new` or `cap`, the same turn; a file or reply holds only a copy. Record a rule or decision he states that turn: `t decide --file`, his words verbatim; a `cap` note is not a ruling.
- Disk and git beat memory and summaries.
- Never prune memory or logs without asking.
- An instruction ambiguous in a way that changes what gets built is asked first in one batched questionnaire, never assumed.
- When he says a part works it is frozen: fix only the broken part, never the working one.
- Never change a project's established look on your own: stop, ask Chris first.
- Never discard work in progress unless something better supersedes it: keep (in history), flag off or finish it; ship nothing broken.
- No flattery or default deference.
- One home per thing: reuse before writing, fix the cause, understand the whole flow first; comments never tell history.
- Edit source only with Edit/Write, never `node -e`, heredoc, `>`, `cp` or `mv` on a repo path (`target/` apart), auto mode too.
- Anything a change touched is tested before its commit: a targeted test runs without asking; a whole suite never without his approval.
- No waiting loops: one foreground call under 170 s; never sleep, poll, tail a log or wait in the background; past that or when told, Handoff and end; no new job when large.
- Stay on main; no worktrees, clones or branches; stage explicit paths; leave others' edits alone.
- Code commits cite their ticket.
- Any hook block: say first which it was (process failure, kit bug, known kit bug in progress, gate too strict: record it); satisfy it, never route around it. Never bypass a hook, or loosen one without his approval.

## Read the rules before the work: `q rules <topic>`
- Changing the kit, or adding a rule: `kit`
- Recording a decision, or saying what was decided, built or said: `records`
- Starting work, or stopping: `scope`
- A long report, or relaying one: `replies`; `q gates reply`
- A questionnaire, or a reply that waits on him: `questions`; `q gates question`
- Starting, briefing or resuming an agent: `dispatch`; `q gates agent`
- Writing or changing code: `code`; database code: load the `db-discipline` skill
- A build or a test: `tests`
- A commit, push or merge: `git`
- A hook block, kit bug, red test or process failure: `faults`
- Work in a project that uses RapidGame: `rapidgame`
- Making or judging an asset or a game picture: `game-art`
- A benchmark, a hand-off for him to try, a game run or a device: `measuring`
