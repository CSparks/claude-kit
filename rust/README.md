# The hook system in Rust

One resident service answers the Claude Code hook events; the hooks are ported from JavaScript (KIT-D216, KIT-T2283).
The old scripts lie in `hooks/legacy/` for reference and for the parity tests; those a kit script still loads are in `hooks/`.

## Crates

Each crate may use only the crates above it.

| Crate | Holds |
|---|---|
| `kit-base` | paths, files, processes, time, session identity |
| `kit-store` | the work store, registry, configuration, session and turn state |
| `kit-shell` | reading of Bash and PowerShell commands |
| `kit-broker` | the build broker's state as the hooks read it |
| `hook-core` | the event, the call, the answer and the `Check` trait; the wiring table and the riders; runs the checks of an event, records them and merges their answers |
| `hook-<topic>-rules` | what several hooks share |
| `hook-<script name>` | one ported hook or rider each |
| `hook-service` | the resident program that answers Claude Code; its list of ported hooks |
| `kit-service-link` | how a program reaches the resident service: its lease, the HTTP, the proof; a command line sent to it, or run by the program itself when none answers |
| `hook-parity` | tests only: a JavaScript hook and its port on the same input |
| `kit-sweep` | clears old build output under the size limits; the service runs it after a build, `kit-build sweep` where none answers |
| `kit-q` | the search command `q`: `code`, `sym`, `file`, `lines` and `show`; any other verb goes to `scripts/q.mjs` (KIT-T2574) |

A JavaScript file that needs a crate below its own moves down to that crate, or is split; its owner records the move in the
ticket. No upward dependency and no copy of a function in two crates.

## Port rules

- **Same answers.** The JavaScript is the specification. The JavaScript is not touched.
- **A hole in a gate is closed here (KIT-D217).** When ordinary agent use can get a call past a gate that should stop it, the Rust
  refuses it: only stricter, never looser. It takes two tests, one for the input that got through and one for harmless text of the
  same shape, and an entry in the list of deliberate differences that `hook-parity` reads. Each file gets one round of review
  fixes. Any other fault is kept as it is and reported.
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

## How to port a hook

`crates/hook-context7-ledger` is a whole one: copy its shape.

1. **One crate per hook**, `crates/hook-<script name without .mjs>`. Write `Cargo.toml` and `src/lib.rs` in the same message, manifest
   first: a member folder without both stops every cargo command in the workspace. `hook-core` is a path dependency,
   `hook-core = { path = "../hook-core" }`; take the library crates you need from the workspace. No other file is yours: the service's
   owner adds the hook to its list, and the events, tools, order and time limit come from the JavaScript wiring. Leave
   `rust/Cargo.lock` out of your commit: it holds every writer's dependencies at once.
2. **Export `pub const CHECK: &dyn Check`** for a type with no fields. `name` is the script's name, `check_id` is what the script passes
   to `checkFault` for an error of the whole hook, `run` reads one `Call` and gives one `Answer`.
3. **Return where the JavaScript exits.** The table at the top of `hook-core/src/answer.rs` gives the twin of each exit, print and fault.
   `?` on any error is the outer `catch` with `checkFault`; `Answer::fault` is a `checkFault` after which the hook goes on.
4. **Take everything from the call:**

   | JavaScript | Rust |
   |---|---|
   | `await payload()` | `call.payload`, already read; one that cannot be read reaches no check |
   | `process.cwd()` | `call.cwd` |
   | `gitRoot()` with no argument | the root of `call.work_dir()` |
   | `process.env.X \|\| other` | `call.env.non_empty("X")` |
   | `new Date().toISOString()`, `Date.now()` | `call.iso_now()`, `call.clock.now_ms` |
   | `subagentId(p)`, `hookTranscript()` | `call.agent()`, `call.transcript()` |
   | a path from `import.meta.url` | `call.kit_root` |
   | `gitRoot()`, `adopted()` | `call.root()`, `call.adopted()` |
   | `git rev-parse HEAD`, `git branch --show-current` | `call.head()`, `call.branch()` |
   | `git status --porcelain` | `call.tree_state()` |
   | a read of `.ai/config.yml`, of a file other hooks read too | `call.config()`, `call.file_text(path)` |
   | `pathExcluded(…)` | `call.excluded(check_id, file)` |

   The last five rows are facts of the event: worked out on the first ask and shared by all its checks. Only `tree_state` normally
   starts a program, one `git status` for them all. Its `Err` means git could not say, never a clean tree.
   Several sessions run the same check at once. Keep nothing between calls but constants and compiled patterns. The service's
   own environment and working directory belong to no session: a test in `hook-core` refuses `std::env::var`, `set_current_dir`
   and `process::exit` in a hook crate.
5. **Nothing can stop a running check.** Past its limit the core answers without it and it runs on. Between slow steps, and before a
   lasting write that follows slow work, ask `call.time_is_up()`. State no event, tool or time limit: they are the core's.
6. **Two more methods, for the few hooks the launcher treats apart.** `at_limit` says what stands for the answer when the time ran out or
   the check crashed (`hand-write-detect` has the commit hold what it could not judge, `pre-write` records the file as unchecked). `call_refused` runs when any check
   refused the call, so a check forgets what it kept for after it.
7. **State what it costs.** `budget()` is the time and the programs of one run on the ordinary path, `Budget::ORDINARY` unless you
   write it: 50 ms and no program. A hook that cannot do without a program says so there, with the reason. A dearer path that the call
   itself tells apart (an event, a commit) is declared in `budget_for(call)`, so that an ordinary call is still measured against
   `budget()`. Programs start only through
   `kit_base::exec` or `kit_base::runner`, which count them: `Command::new` in a hook crate fails a test. A value worked out from one
   file is kept across events with `kit_base::file_memo::FileMemo`.
8. **Test with `hook_core::testing`:** `TestCall` starts with an empty environment and a clock that stands still, `TempDir` cleans up
   after itself. `TestCall::assert_within(CHECK, CHECK.budget())` fails when an ordinary event costs more. Port the cases of
   `hooks/legacy/<name>.test.mjs` (or `hooks/`), then `cargo test -p hook-<name> -j 2`.

A library file that several hooks share goes to one crate of its own, never into two hooks. A hook that joins the service's list
(`hook-service/src/hooks.rs`) is run on the ordinary events of `hook-service/tests/whole_events.rs`, on which its budget is proved: add
the event there when none reaches it. What a shell call changed is asked of `tree-changes`, never of git.

What a check keeps in memory is gone when another service takes over: anything that must outlast that lies in a file.

A hook the JavaScript does not have gets a line in `RUST_ONLY` of `hook-core/src/wiring.rs`. A JavaScript hook that gets no port because
others do its work gets one in `REPLACED`, with the tools it leaves to them; it may keep a port of its own for its other tools. One the
maintainer took out gets one in `RETIRED`.

## Publishing and going back

`npm run publish:runtime` builds the programs of `published-programs.json` in release from the export of HEAD and puts them in
the copy's `bin/`; with one missing, `current` does not move. Nor does it when the export's `hooks/hooks.json` has no call
judged, or names a file the export does not hold.

There are two publishers, and `scripts/publish-runtime` starts one of them: `kit publish` of the published copy (`kit-publish`), or,
with `CLAUDE_KIT_PUBLISH=node`, scripts/runtime-publish.mjs of the checkout, the way back and the way in on a machine without a
published kit. They keep the same folder in the same form and hold the same lock, so either can go back from what the other
published. `kit publish` is always the one published last: a change of it takes effect one publish later. Where the two differ, the Rust one keeps more: a copy a program was started from through a link, a
copy with an open file, and every copy while the project registry or the running processes cannot be read. Every delete goes through
`kit_base::guarded_delete`. `kit-publish/tests/beside_the_script.rs` runs both side by side; with
`KIT_PUBLISH_COPY_OF=<runtime folder>` it starts from copies of that folder, which takes minutes.

A publish, `npm run publish:back` (`current` returns to the copy it left; again: forward) and `npm run service:restart` (no publish) then put
a service of the copy `current` names in the place of the running one and print which one answers. There is no gap: the new one opens a port
of its own, answers one event of each kind, opens the database and only then takes the lease in one step. The old one goes on for eleven
minutes for the calls that began with it, and ends. A new one that crashes, hangs or fails that check changes nothing: the old one answers,
each session is told once, the command ends with exit code 1, and that copy is not tried again for an hour unless asked for. A copy from
before the service holds no program, so the running service stays. Without the command a running service looks at `current` every 60 s.

One machine starts at most 5 services a minute and 12 an hour, counted in `starts/` of the service's folder (`hook-service/src/starts.rs`).
An event that reaches no service is answered by one run of `hook-service --answer`; each is a line in `fallbacks.jsonl` there. The file `off`
in `~/.claude/claude-kit-hook-service` stops the service without moving `current`: each event then starts that one program.

A session loads `hooks.json` and `hooks/service-module` once, so a change there needs a new session; a change of any hook does not.
The exception is a tool that had no hook before: `hooks/service-module/wiring.js` lists the tools whose events are sent at all, and
`hook-service/tests/module_events.rs` fails until it has the new one.

`hooks/service-module/module.js` sends every event to the service. A tool call without an answer is refused; any other event goes on
without its hooks and the transcript says so. When the person stops the turn, no hook is waited for. Where the module does not load, no
kit hook runs at all: `loaded.mjs`, the one command in `hooks.json`, says that at the start of the session.
`kit-hook loaded` says the same without Node; `hooks.json` does not name it yet.

The door asks the system which program sent an event (`hook-service/src/door/program`). That folder builds alone for another system:
`rustc --edition 2021 --test --target x86_64-unknown-linux-musl -C linker-flavor=ld.lld -C linker=<rust-lld> hook-service/src/door/program/mod.rs`
gives a program that runs its tests in WSL. The macOS part has never run on a Mac, and only Windows hands the open port from one door to
the next.

## What the hooks cost

`hook-service --times` prints a row per hook: runs, runs an hour, the peak minute and who drove it, median, p90 and longest time,
programs started and runs over the budget. A hook that is often over its budget, runs too often, or gets the same call again and again
has one kit ticket filed, and the main thread is told to have the cause reviewed. A hook that passes its time limit, crashes or fails open
has one ticket filed for each of these causes a day. No event waits for a filing of either sort. The limits are in `hook-core/src/budget.rs`.

Many agents call at once, and two things then stand in one line for the whole machine: a file access (about 40 microseconds, a plain
`exists` too) and the start of a thread. Ask the disk once per event and pass the answer on, list a folder instead of testing its
files one by one, and start no thread of your own. Hold no lock across a file access, a program or a wait. The core runs checks on
threads it uses again, and one stuck check takes no place from another session.
What is slow and the same for many callers runs once for all of them: `kit_base::shared_run::SharedRuns` gives an event a run that began
after it, as `git status` and the listing of a repo do.
`cargo test --release -p hook-service --test load -- --ignored --nocapture --test-threads 1` measures 1 to 40 callers, on an ordinary
mix of calls and on shell calls that can write in a repo of 3,000 files.

## Tests

Port the cases of the JavaScript test beside the module it covers. Where a function is pure, also compare it with the JavaScript
on the same inputs, so agreement is measured and not assumed.
