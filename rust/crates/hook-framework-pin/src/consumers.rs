//! The pins the other registered consumers of a framework record, from each one's HEAD alone
//! (framework-pin/consumers.mjs).

use hook_session_rules::framework_pin::submodule::{gitlink_of, submodule_path};
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::frameworks::frameworks::Framework;
use kit_store::registry::{read_registry, registry_path};

fn key(path: &str) -> String {
    jspath::resolve(Style::native(), path, &[]).replace('\\', "/").to_lowercase()
}

/// `(project, sha)` in registry order; a project without the submodule checked out is skipped. One git per consumer.
pub fn other_consumer_pins(
    root: &str,
    framework: &Framework,
    frameworks_of: &dyn Fn(&str) -> Vec<Framework>,
    env: &Env,
) -> Vec<(String, String)> {
    let registry = read_registry(&registry_path(env));
    registry
        .projects
        .keys()
        .filter_map(|name| {
            let path = registry.project(name).filter(|path| key(path) != key(root))?;
            let uses = frameworks_of(path).into_iter().find(|f| f.name == framework.name)?;
            let sub = submodule_path(path, &uses)?;
            let sha = gitlink_of(path, &sub, env).text().to_string();
            (!sha.is_empty()).then(|| (name.clone(), sha))
        })
        .collect()
}
