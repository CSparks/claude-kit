# Deliberate differences from the JavaScript

Each makes a gate stricter. The JavaScript is unchanged.

| Module | Input | JavaScript | Rust |
|---|---|---|---|
| `branch_ops` | `git checkout -t origin/x`, `--track origin/x` | passes | refused: creates a branch |
| `branch_ops` | `git checkout -bnew`, `-qb new`, `--orphan=x` | passes | refused: creates a branch |
| `branch_ops` | `git checkout -b x --`, `git checkout feature --` | passes | refused: a bare trailing `--` restores no file |
| `branch_ops` | `git checkout <name only a remote has>` | passes | refused when the caller's `is_remote_only` says so |
| `branch_ops` | `git stash branch x` | passes | refused: creates a branch and moves to it |
| `crate_folder_gate` | a crate with no target after a write (KIT-T2295) | one advisory for every write | `crate_batch` tells the manifest write (target is the next write) from any other (left broken); both are reported |

`git checkout <ref> --` is placeholder text in the tests' corpus: its `ref` is refused only where the repo has a
branch of that name, as for `checkout feature --`.

## Read by the comparison

`tests/compare.rs` allows the Rust to be stricter only on a command holding one of these texts.

- git: `checkout -t origin/x`
- git: `checkout --track origin/x`
- git: `checkout -bnew`
- git: `checkout --orphan=x`
- git: `checkout -b x --`
- git: `checkout feature --`
- git: `stash branch x`
- git: `checkout <ref> --`
