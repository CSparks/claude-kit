//! How long a wait may block so its Bash call never outlives the harness (scripts/broker/wait-limits.mjs).

pub const HARNESS_FOREGROUND_S: u64 = 180;
pub const DEFAULT_TOOL_TIMEOUT_S: u64 = 120;
pub const TOOL_MARGIN_S: u64 = 10;
pub const DEFAULT_WAIT_S: u64 = 100;
pub const MAX_FOREGROUND_WAIT_S: u64 = HARNESS_FOREGROUND_S - TOOL_MARGIN_S;
