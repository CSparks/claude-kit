//! `builds`: who builds on this machine, and long commands run once in a process that outlives its caller.

mod answers;
mod audit;
mod cancel;
mod describe;
mod ended;
mod folders;
mod limit;
mod live;
mod outside;
mod owner;
mod readout;
mod rebuilt;
mod record;
mod run;
mod shell;
mod stale_link;
#[cfg(test)]
mod testing;
mod usage;
mod wait;
mod worker;
mod writer;

pub use answers::run;

/// Followed by a record's path: carries that run out. A `--run` starts itself again with it.
const WORKER: &str = "--worker";

fn now_ms() -> i64 {
    kit_base::clock::Clock::system().now_ms
}
