//! The deploy target a project has (scripts/devices.mjs, deck-config.mjs): the Steam Deck, for a project whose
//! config carries a `deck:` block.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::paths::project_name;
use kit_store::registry::{read_registry, registry_path};
use serde_json::Value;

use super::alerts::pending_alert;
use crate::Ctx;

const RESERVED_ENV: [&str; 7] = ["PATH", "HOME", "SHELL", "IFS", "ENV", "BASH_ENV", "BASH_FUNC_"];
const RESERVED_PREFIX: [&str; 4] = ["LD_", "RUSTC", "RUSTUP_", "CARGO"];
const DEFAULT_KEY: &str = "~/.ssh/steamdeck";

struct Target {
    host: String,
    user: String,
    key: String,
}

fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// A plain token: what may be spliced into a shell command unquoted.
fn token(text: &str) -> bool {
    text.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = text.strip_prefix(quote).and_then(|t| t.strip_suffix(quote)) {
            return inner;
        }
    }
    text
}

/// Whether the `deck:` block of a config names a game that can be deployed.
pub fn deployable(config: &str) -> bool {
    let text = config.replace("\r\n", "\n");
    let mut lines = text.split('\n');
    if !lines.by_ref().any(|line| line.trim_end_matches([' ', '\t']) == "deck:") {
        return false;
    }
    let (mut bin, mut toolchain, mut name, mut cargo) = (String::new(), None::<String>, String::new(), false);
    let mut env_keys = Vec::new();
    let mut in_env = false;
    for line in lines.take_while(|line| line.is_empty() || line.starts_with([' ', '\t'])) {
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len();
        let Some((key, raw)) = body.split_once(':') else { continue };
        let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if indent == 0 || key.is_empty() || key.starts_with(|c: char| c.is_ascii_digit()) || !key.bytes().all(word) {
            continue;
        }
        let raw = raw.trim();
        if in_env && indent > 2 {
            env_keys.push(key.to_string());
            continue;
        }
        in_env = key == "env" && raw.is_empty();
        match key {
            "bin" => bin = unquote(raw).to_string(),
            "toolchain" => toolchain = Some(unquote(raw).to_string()),
            "name" => name = unquote(raw).to_string(),
            "cargo" => cargo = !raw.is_empty(),
            _ => {}
        }
    }
    let reserved = |key: &String| {
        RESERVED_ENV.iter().any(|r| key == r || (r.ends_with('_') && key.starts_with(r))) || RESERVED_PREFIX.iter().any(|p| key.starts_with(p))
    };
    !bin.is_empty() && cargo && token(&bin) && toolchain.is_none_or(|t| token(&t)) && !env_keys.iter().any(reserved) && !name.contains(['\r', '\n'])
}

fn target(call: &Call) -> Option<Target> {
    let home = call.env.home_dir();
    let file = call
        .env
        .non_empty("CLAUDE_KIT_STEAMDECK")
        .map_or_else(|| jspath::join(Style::native(), &[&home, ".claude", "steamdeck.json"]), str::to_string);
    let found: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let text = |key: &str| found.get(key).and_then(Value::as_str);
    let host = text("host")?.to_string();
    let user = text("user").unwrap_or("deck").to_string();
    let port_ok = found.get("port").is_none_or(|p| p.is_null() || p.as_i64().is_some());
    if !token(&host) || !token(&user) || !port_ok {
        return None;
    }
    let key = text("key").unwrap_or(DEFAULT_KEY);
    let key = key.strip_prefix('~').map_or_else(|| key.to_string(), |rest| format!("{home}{rest}"));
    Some(Target { host, user, key })
}

pub fn section(ctx: &mut Ctx) {
    let found = lines(ctx.call, &ctx.root);
    ctx.out.extend(found);
}

pub fn lines(call: &Call, root: &str) -> Vec<String> {
    let project = project_name(root);
    if !token(&project) {
        return Vec::new();
    }
    let registry = read_registry(&registry_path(&call.env));
    let repo = registry.project(&project).unwrap_or(root);
    let Some(config) = call.file_text(&jspath::join(Style::native(), &[repo, ".ai", "config.yml"])) else { return Vec::new() };
    if !deployable(&config) {
        return Vec::new();
    }
    let Some(Target { host, user, key }) = target(call) else { return Vec::new() };
    let scripts = slashed(&jspath::join(Style::native(), &[&call.kit_root, "scripts"]));
    let key = slashed(&key).replacen(&slashed(&call.env.home_dir()), "~", 1);
    let mut out = vec![
        "--- DEVICES / DEPLOY TARGETS (you HAVE access; use the kit script) ---".to_string(),
        format!(
            "  Steam Deck {user}@{host}: node {scripts}/deck-deploy.mjs {project} (build+push); log: ssh -i {key} {user}@{host} 'tail -n 50 ~/Games/{project}/last-run.log'"
        ),
    ];
    if let Some(alert) = pending_alert(call, "CLAUDE_KIT_DECK_HOME", "deck-deploy") {
        out.push(format!("  {alert} (tell the maintainer now; never wait on the device)"));
    }
    out.push(String::new());
    out
}
