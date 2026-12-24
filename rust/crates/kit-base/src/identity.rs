//! The maintainer's alias: `KIT_USER`, else the registry's `user` field (which the caller reads), else `user`.

use crate::env::Env;
use crate::jstext;

pub const DEFAULT_USER: &str = "user";

pub fn resolve_user(env: &Env, registry_user: Option<&str>) -> String {
    [env.get("KIT_USER"), registry_user]
        .into_iter()
        .flatten()
        .map(jstext::trim)
        .find(|name| !name.is_empty())
        .unwrap_or(DEFAULT_USER)
        .to_string()
}
