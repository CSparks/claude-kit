---
id: KIT-T2047
title: hook-entry-run: the substitution reader (hooks/lib/shell-substitutions.mjs, ce4a700d) third review round, two medium: the outer text is…
type: bug
status: todo
priority: high
milestone:
labels: [kit-bug]
links: []
files: []
supersedes:
superseded_by:
created: 2026-12-17T21:01:46Z
updated: 2026-12-17T21:01:46Z
---

## Description
hook-entry-run: the substitution reader (hooks/lib/shell-substitutions.mjs, ce4a700d) third review round, two medium: the outer text is not held to the same unmodelled-construct rules as a substitution body (PowerShell here-strings and block comments, curly quotes), and a hash after a closing parenthesis, less-than or greater-than sign is not read as a comment start; apply one shared unmodelled-construct check to outer text and bodies, and treat any unquoted hash not preceded by a word character as unreadable (automated security review 2026-12-17)

kit-bug-shape: cap:bug:hook-entry-run-the-substitution-reader-hooks-lib:e7058ffc
first seen in claude-kit. Filed automatically (KIT-T286): every kit bug is a ticket and needs an agent dispatched to fix it (filing dispatches nothing).

## Acceptance Criteria
<!-- each a checkable observation; t tick checks these as they pass -->
- [x] One shared unmodeled-construct check holds outer text and bodies; a hash not after a word character, PowerShell here-strings, block comments and curly quotes are unreadable in both positions

## Plan
1.

## Notes
Construct classes: 8 modeled (plain words, single quotes, double quotes, backslash or PowerShell-backtick escapes, nested dollar-paren, backtick pairs, a simple dollar-brace name, balanced bare parentheses) versus 13 refused as unreadable (dollar-quote, dollar-bracket, double-paren arithmetic, a dollar-brace with an operator, a hash comment by the shell-lexer rule, heredoc and here-string, case, double-bracket, PowerShell here-strings, PowerShell block comment, typographic quotes under PowerShell or an unknown shell, an unclosed quote or substitution, a stray or unclosed parenthesis). One check (unmodeledAt) now serves outer text and bodies; the hash rule is the shell-lexer PLAIN_HASH_LEAD, exported from shell-lexer-rules.mjs, not a second table. Three rounds found the same pattern, constructs outside the model; the model is now an allowlist, so a further round can only find a modeled construct read wrongly, a much smaller surface. Tests: shell-substitutions-positions (outer and body positions, bash and PowerShell), -unmodeled, -quoted, shell-lexer 73, hook-entry-run, source-shell-gate-substitution-code pass.

## History
- [2026-12-17 21:01] (created) bug — hook-entry-run: the substitution reader (hooks/lib/shell-substitutions.mjs, ce4a700d) third review round, two medium: the outer text is…
- [2026-12-17 21:08] (comment) criterion added: One shared unmodeled-construct check holds outer text and bodies; a hash not after a word character, PowerShell here-strings, block comments and curly quotes are unreadable in both positions
- [2026-12-17 21:08] (comment) ticked: One shared unmodeled-construct check holds outer text and bodies; a hash not after a word character, PowerShell here-strings, block comments and curly quotes are unreadable in both positions
