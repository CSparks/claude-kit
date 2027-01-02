# Global engineering contract

For every repo; the standing-rules block is not repeated here. Edit the sources, not `~/.claude/CLAUDE.md`.
Every rule in full, with exceptions and his words: `<kit>/docs/rules/contract.md` (read the named section, not the file).

## Using the kit
- Search: `q code <text>`, `q sym <name>`, `q file <glob>`, `q fts <terms>` (work items), `q show <id>`. Never grep or rg.
- File: `cap bug|feature "<text>"` (`--project claude-kit` for kit faults and process failures), `t new`; `q fts` first.
- His ruling or directive: `t decide --file` that same turn, his words verbatim; a `cap` note is not a ruling.
- Flush the anchor (`t session "<state + next steps>"`) at every commit, landing receipt and decision, the same turn, before replying.
- Code commits cite their ticket. Read a decision with `q show <id>` before saying he made it.

## Every turn
- No flattery or default deference. A claim about code you did not touch has a pointer or says "not checked".
- File changes need a bill of work he signed; inside it, work until done. Confer on anything not discussed in this context.
- Lead with the result; end with what he can try, or `[no-test: <reason>]`. Never hand him a test command.
- Disk and git beat memory and summaries. Never prune memory or logs without asking.
- One home per thing: reuse before writing, fix the cause, understand the whole flow first; comments never tell history.

## Read the section before the work (find it: `q code "<heading>" --dir <kit>/docs/rules/contract.md`, then Read from there)
- Writing or changing code: "ARCHITECTURE", "DEVELOPMENT PRINCIPLES", "SELF-COMMENTING CODE". Database code: load the `db-discipline` skill.
- A questionnaire, or a reply that waits on him: "DECISIONS", "QUESTIONNAIRE PROTOCOL"; `q gates question`.
- Dispatching an agent: "SUBAGENT DISPATCH", "Delegation COST"; `q gates agent`.
- A hook block, kit bug or process failure: "Process failures and kit bugs", "HOOK CONTRACT".
- A commit, push or framework sync: "GIT WORKFLOW". A build or test: "WORKING RULES" (the tests rules).
- A RapidGame asset or game picture: "Modular" (realism rule), "Screenshots".
