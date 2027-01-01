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
| a crates.io record | the license is read from `crate`, which holds none | read from the version entry asked for | `a_crate_is_judged_by_the_license_of_its_version_entry` |
| `AND` and `OR` expressions, and a list of licenses (every one must pass) | judged by the first word | every `AND` part permissive, one `OR` part enough; `GPL-3.0 OR MIT` passes | `every_and_part_must_be_permissive_and_one_or_part_is_enough` |
| words that are no package: past a redirect, a pipe or a newline, the value of an option, an install named in quoted text | each is looked up | only the words of an install command itself are; a line whose quoting cannot be resolved adds none, nor does any below it | `only_the_packages_of_an_install_command_are_read` |
| `<alias>@npm:<target>` | the alias is looked up | the target is | `an_alias_is_judged_by_its_target` |
| `<pkg>@<version>` | the version is dropped | looked up as asked | `the_version_asked_for_is_looked_up` |
| a package no lookup answered for | listed as license OK | listed as not checked; the command still passes | `a_package_that_could_not_be_checked_is_not_listed_as_ok` |
