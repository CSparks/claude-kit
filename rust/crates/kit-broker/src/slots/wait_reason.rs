//! Why a queued build waits (scripts/broker/build-wait-reason.mjs). Builds of one target folder take turns, because cargo
//! locks the folder while it compiles. One behind such a lock holds no cores and holds up nobody.

use serde_json::Value;

use super::build_grant::{Ask, Room, GIB};
use super::build_width::Width;
use super::queue_order::text;
use crate::jobs::JOB_MEM_GIB;

/// The phase of a hold that compiles no more.
pub const RUNNING: &str = "running";
pub const COMPILING: &str = "compiling";

fn slash(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Whether two paths name one target folder.
pub fn same_folder(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && slash(a) == slash(b)
}

fn overlaps(a: &Value, b: &Value) -> bool {
    let keys = ["targetDir", "buildDir"];
    keys.iter().any(|x| keys.iter().any(|y| same_folder(text(a, x), text(b, y))))
}

/// The hold whose folder lock `ticket` waits for.
pub fn lock_holder<'a>(ticket: &Value, holds: &'a [Value], width: Width) -> Option<&'a Value> {
    if width == Width::Full {
        return None;
    }
    holds.iter().find(|h| text(h, "phase") != RUNNING && overlaps(h, ticket))
}

/// Whether an earlier ticket of `queue` waits for the same folder.
pub fn behind_same_folder(queue: &[&Value], ticket: &Value, width: Width) -> bool {
    let Some(at) = queue.iter().position(|t| text(t, "name") == text(ticket, "name")) else { return false };
    width != Width::Full && queue[..at].iter().any(|t| overlaps(t, ticket))
}

/// The words of the readout for one waiting build. `parked` is whether it waits for another writer's edit.
pub fn wait_reason(ticket: &Value, queue: &[&Value], parked: bool, room: Room, width: Width) -> String {
    if parked {
        return "another writer's edit to land first (the start waits for it, and holds nobody up)".to_string();
    }
    if let Some(lock) = lock_holder(ticket, room.holds, width) {
        return format!("the folder lock held by pid {} ({})", lock["pid"], text(lock, "label"));
    }
    if behind_same_folder(queue, ticket, width) {
        return "an earlier build of the same folder, which starts first".to_string();
    }
    let ask = Ask::of(ticket, room.budget);
    let (free, want, need) = ((room.budget - room.taken()).max(0), ask.cores.min(room.budget), ask.least(room.budget));
    if need > free {
        return format!("cores: wants {want}, {free} free");
    }
    if !room.holds.is_empty() && room.memory_cores() < need as f64 {
        let gib = (room.commit_free / GIB).floor();
        return format!(
            "memory: wants {want}, {free} cores free, but {gib} GiB commit memory is free and a start on {need} cores needs {} GiB ({JOB_MEM_GIB} GiB a core)",
            need * JOB_MEM_GIB as i64
        );
    }
    format!("its own start: wants {want}, {free} free, so the cores are there; an earlier build that fits, free memory or this build's next queue poll comes first")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_intermediate_directory_holds_both_builds() {
        let a = serde_json::json!({"targetDir":"a", "buildDir":"shared"});
        let b = serde_json::json!({"targetDir":"b", "buildDir":"shared"});
        assert!(lock_holder(&a, &[b], Width::Scope).is_some());
    }
}
