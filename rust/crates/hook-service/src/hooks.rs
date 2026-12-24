//! The ported hooks. An event is answered here once every hook and rider wired to it is on this list.

use hook_core::Check;

pub fn ported() -> Vec<&'static dyn Check> {
    vec![hook_context7_ledger::CHECK, hook_subagent_gate_guide::CHECK, hook_workflow_gate::CHECK]
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::riders::RIDERS;
    use hook_core::wiring;

    #[test]
    fn every_port_is_of_a_wired_hook_or_a_rider_and_is_listed_once() {
        let names: Vec<&str> = ported().iter().map(|check| check.name()).collect();
        for name in &names {
            assert!(wiring::wired().any(|w| w.hook == *name) || RIDERS.iter().any(|r| r.hook == *name), "{name} runs on no event");
            assert_eq!(names.iter().filter(|other| *other == name).count(), 1, "{name} is listed twice");
        }
    }
}
