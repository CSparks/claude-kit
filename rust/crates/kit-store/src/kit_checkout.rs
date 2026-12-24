//! Is a directory the claude-kit checkout: its package.json is named claude-kit (hooks/lib/kit-checkout.mjs).

use std::path::Path;

const KIT_PACKAGE: &str = "claude-kit";

pub fn is_kit_checkout(tree: &Path) -> bool {
    std::fs::read(tree.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&bytes)).ok())
        .is_some_and(|v| v.get("name").and_then(|n| n.as_str()) == Some(KIT_PACKAGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_kit_package_counts() {
        let dir = std::env::temp_dir().join(format!("kit-store-checkout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_kit_checkout(&dir));
        std::fs::write(dir.join("package.json"), r#"{"name":"other"}"#).unwrap();
        assert!(!is_kit_checkout(&dir));
        std::fs::write(dir.join("package.json"), r#"{"name":"claude-kit"}"#).unwrap();
        assert!(is_kit_checkout(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
