//! A repo entry with `remote: none` (scripts/broker/no-remote.mjs).

pub const NO_REMOTE: &str = "none";

pub fn has_remote(remote: &str) -> bool {
    !remote.is_empty() && remote != NO_REMOTE
}

/// Why a repo entry cannot be remote-less.
pub fn no_remote_refusal(name: &str, remote: &str, submodule: bool, pre_push: bool) -> Option<String> {
    if has_remote(remote) {
        return None;
    }
    if submodule {
        return Some(format!(
            "broker.repos {name}: remote: {NO_REMOTE} cannot be a submodule lane; a pin names a commit that is on the submodule's remote"
        ));
    }
    pre_push.then(|| {
        format!("broker.repos {name}: pre_push: true needs a remote; the gate runs before a push and a remote-less repo pushes nothing")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_submodule_or_a_pre_push_gate_needs_a_remote() {
        assert_eq!(no_remote_refusal("a", "origin", true, true), None);
        assert_eq!(no_remote_refusal("a", "none", false, false), None);
        assert!(no_remote_refusal("a", "none", true, false).is_some_and(|r| r.contains("submodule lane")));
        assert!(no_remote_refusal("a", "none", false, true).is_some_and(|r| r.contains("pre_push")));
        assert!(!has_remote(""));
    }
}
