# Deliberate differences from the JavaScript

The JavaScript is unchanged. The first two make the gate looser: what it cannot read passes (KIT-D219's rule, applied
to this check).

| Input, from a subagent | JavaScript | Rust |
|---|---|---|
| a line the reader cannot make out (an unclosed quote, `$((`, an indexed or operator expansion, an unclosed group) that runs no hook it can see | refused as unreadable | passes |
| a heredoc fed to node or python whose body does not run an entry by name | refused unless the body is shown harmless | passes |
| a heredoc a data command reads with nothing piped on and no script file written: a commit message or a note that names a hook | its lines are judged as commands | passes |
| the hook entry names | read from `hooks.json` | the service's wiring table and the runners beside it |
