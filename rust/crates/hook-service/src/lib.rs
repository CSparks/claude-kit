//! The resident program that answers Claude Code's hook events. One runs per machine, on 127.0.0.1; its lease file names the
//! port and the token every request must carry. Its clients are the in-process module `hooks/service-module` in Claude Code and
//! the program `kit-hook` in Codex.
//!
//! ```text
//! hook-service --root <kit folder>            run until no session needs it
//! hook-service --root <kit folder> --start    start one in the background unless one answers, and wait for it
//! hook-service --root <kit folder> --restart  put a fresh one in the place of the running one, with no gap, and name it
//! hook-service --root <kit folder> --answer   answer the one event on standard input, without a service
//! hook-service --root <kit folder> --door     run as the door of Claude Code's `http` hook lines ([`door`])
//! hook-service --times                        print what the web page waits for, what every hook cost and how often it ran
//! ```
//!
//! `POST /event/<name>` takes `{ payload, env, cwd }` and gives `{ status, stdout, stderr }`, what the event's hook lines
//! would have ended with, in the form of [`proof`]. Any other answer means nothing judged the event and the client starts
//! one program with `--answer`. `POST /command/<name>` answers a line of `q`, `t`, `cap` or `builds` ([`command`]), so its
//! program only sends it and prints. `GET /health` needs no token; a client asks it first, to see that the port is the service's.

pub mod ahead;
pub mod claude;
pub mod client;
pub mod codex;
pub mod command;
pub mod door;
pub mod event;
pub mod excess;
pub mod failures;
pub mod hooks;
pub mod later;
pub mod lifetime;
pub mod loaded;
pub mod meter;
pub mod modes;
pub mod once;
pub mod page_port;
pub mod pause;
pub mod resident;
pub mod said;
mod self_check;
pub mod server;
pub mod session_env;
pub mod sessions;
mod slow_starts;
pub mod start;
mod starts;
pub mod times;

pub use kit_service_link::{files, http, lease, proof};
