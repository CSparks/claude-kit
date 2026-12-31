//! `publish`: seals the committed kit into the runtime folder every session runs from, and goes one step back.
//!
//! ```text
//! kit publish --repo <checkout> [--runtime <dir>] [--keep N]   HEAD's tree as <runtime>/<sha>, then `current` leads there
//! kit publish --repo <checkout> --back                         `current` returns to the copy it left; again to come forward
//! kit publish --repo <checkout> --followup [<ref>]             the recorded test files, on an export of <ref>, else HEAD
//! kit publish --restart-service                                a fresh hook service of the copy `current` names
//! ```
//!
//! The first two refuse outside `npm run publish:runtime` and `npm run publish:back`. The working tree is never published.
//! `current` moves last, and only when the run they belong to was not asked to end before (`run_end` of kit-broker). Their
//! last line says where `current` then leads: `LIVE` when that is what was asked for, else `NOT LIVE`.
//! `rust/faulty-copies.json` of the checkout names the copies `--back` refuses. `--back` works without `--repo` too, by the
//! lists of the copy `current` leads to and of the one it would go to, and says so.
//!
//! The runtime folder holds one sealed copy per `<sha>` (the tree of the commit, its programs in `bin/`, their sizes in
//! `program-sizes.json` and hashes in `program-sha256.json`, its web page in `web-page/` and inputs in `page-files.json`), the link
//! `current`, `previous` (the sha `current` left, for the moment of a move with the one left before it on a second line),
//! `cache` (linked into each copy as `.cache`), `cargo-target` (the build folder of the programs, that of the page in its
//! `page/`) and, while one publish runs, `publish.lock`. scripts/runtime-publish.mjs keeps the same folder in the same form
//! without the page, and the two keep each other out.

mod agent_dates;
mod back;
mod children;
mod drift;
mod export;
mod faulty;
mod followup;
mod holders;
mod lock;
mod page;
mod places;
mod programs;
mod prune;
mod seal;
mod service;
pub mod wiring;
mod words;

pub use words::run;
