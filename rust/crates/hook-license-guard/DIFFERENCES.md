# Deliberate differences from the JavaScript (hooks/license-guard.mjs, KIT-D217)

Rows with an entry in `../hook-parity/differences.json` are measured by `tests/parity.rs`; the others by the tests named.

| Input | JavaScript | Rust | Measured by |
|---|---|---|---|
| `npm install`, `yarn add`, `pnpm add` on Windows | `execFileSync('npm')` cannot start `npm.cmd`: every package passes | node runs npm's script, and the license is judged | `the_javascript_starts_no_npm_on_windows`, `npm_is_started_with_the_package_as_an_argument` |
| a quoted crate name holding `'` | pasted into `node -e` source: code in the command runs inside the hook | one encoded argument of `curl`; nothing runs | entry |
| `pnpm install <pkg>`, `pnpm i <pkg>` | not read | read like `pnpm add` | entries |
| a license such as `MIT AND GPL-3.0` | passes on its permissive first word | refused as copyleft | entry |
| a license `UNLICENSED` | passes: the permissive word `Unlicense` matches its start | refused as unlicensed; a permissive word ends where its letters do | entry, `unlicensed_is_not_taken_for_unlicense` |
| `curl` or `npm` cannot be started | silent pass | pass, with a fault the agent reads | `a_missing_program_and_a_command_that_is_no_text_are_faults` |
| a command folder on no local drive, or one git cannot answer for | probed; git failing passes | the packages are judged | `a_folder_on_a_share_is_judged_unprobed`, `a_folder_git_cannot_answer_for_is_judged` |
