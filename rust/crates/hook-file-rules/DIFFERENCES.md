# Deliberate differences from the JavaScript

Each makes a gate stricter. The JavaScript is unchanged.

| Module | Input | JavaScript | Rust |
|---|---|---|---|
| `branch_ops` | `git checkout -t origin/x`, `--track origin/x` | passes | refused: creates a branch |
| `branch_ops` | `git checkout -bnew`, `-qb new`, `--orphan=x` | passes | refused: creates a branch |
| `branch_ops` | `git checkout -b x --`, `git checkout feature --` | passes | refused: a bare trailing `--` restores no file |
| `branch_ops` | `git checkout <name only a remote has>` | passes | refused when the caller's `is_remote_only` says so |
| `branch_ops` | `git stash branch x` | passes | refused: creates a branch and moves to it |
| `tree_delete` | `sudo rm …`, `timeout 5 rm …`, `then rm …`, `{ rm …; }` | no target | the paths are targets |
| `crate_folder_gate` | a crate with no target after a write (KIT-T2295) | one advisory for every write | `crate_batch` tells the manifest write (target is the next write) from any other (left broken); both are reported |
