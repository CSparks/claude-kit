//! What a sweep asks of the machine for one caller: its variables, its folder and the time.

use kit_base::{Clock, Env};
use kit_broker::builds::drives::{drive_of, Drive};
use kit_broker::slots::build_slot_dir::slot_dir;

use crate::guard::{budget_holds, processes, Look};

pub struct Machine<'a> {
    pub env: &'a Env,
    /// A relative path starts here.
    pub cwd: &'a str,
}

/// Milliseconds since 1970.
pub fn now_ms() -> f64 {
    Clock::system().now_ms as f64
}

impl Machine<'_> {
    pub fn look(&self) -> Look {
        Look { processes: processes(), holds: self.holds() }
    }

    pub fn holds(&self) -> Option<Vec<serde_json::Value>> {
        budget_holds(&slot_dir(self.env))
    }

    pub fn drive_of(&self, path: &str) -> Option<Drive> {
        drive_of(self.cwd, path)
    }
}
