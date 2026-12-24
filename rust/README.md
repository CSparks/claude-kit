# The hook system in Rust

One resident service answers the Claude Code hook events; the hooks are ported from `hooks/*.mjs` (KIT-D216, KIT-T2283).
The JavaScript hooks stay in force until the Rust ones give the same answers.

## Crates

Each crate may use only the crates above it.

| Crate | Holds |
|---|---|
| `kit-base` | paths, files, processes, time, session identity |
| `kit-store` | the work store, registry, configuration, session and turn state |
| `kit-shell` | reading of Bash and PowerShell commands |
| `kit-broker` | the build broker's state as the hooks read it |

A JavaScript file that needs a crate below its own moves down to that crate, or is split; its owner records the move in the
ticket. No upward dependency and no copy of a function in two crates.

## Port rules

- **Same answers.** The JavaScript is the specification, faults included. A fault found is reported, never fixed in passing.
- **One Rust module per JavaScript file**, same name with underscores, so a reader finds the twin. Split a file over 300 lines.
- **A process that lives for days.** No `process::exit`, no `set_current_dir`, no `set_var`, no global state that belongs to one
  session. The working directory, environment and clock arrive as arguments. A cache checks that its file is unchanged.
- **No panic on input.** Return an error; the caller decides whether a fault blocks. No `unwrap` on anything read from outside.
- **JavaScript differences to carry over:** string indexes are UTF-16 units, `\s` and `\w` differ between regex engines, a sort is
  stable and compares UTF-16, object keys keep their order. Use `fancy-regex` only for a pattern with lookaround or a
  backreference, and compile each pattern once.
- **Files on disk keep their exact format and locks.** The JavaScript tools go on reading and writing the same files.
- **Start no process** where a file read gives the same answer.
- **Windows, macOS and Linux** all build.

## Tests

Port the cases of the JavaScript test beside the module it covers. Where a function is pure, also compare it with the JavaScript
on the same inputs, so agreement is measured and not assumed.
