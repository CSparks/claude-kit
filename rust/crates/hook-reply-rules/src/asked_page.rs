//! The old static question page, kept as a forwarder to the web UI's Questions section (hooks/lib/asked-page.mjs).

use std::fs;
use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jsjson;
use kit_base::jstext;
use kit_base::Env;
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::registry::{read_registry, registry_path};
use serde_json::Value;

const DEFAULT_PORT: u64 = 4319;
const VITE_PORT: u64 = 5173;
const HOST: &str = "127.0.0.1";

/// The named kit checkout has the page's server installed inside it.
fn has_vite_ui(env: &Env) -> bool {
    let named = env.non_empty("CLAUDE_KIT_REPO").map(str::to_string).or_else(|| {
        read_registry(&registry_path(env)).kit_repo.as_str().map(str::to_string)
    });
    let Some(repo) = named.filter(|repo| !repo.is_empty() && is_kit_checkout(Path::new(repo))) else { return false };
    let ui = Path::new(&repo).join("ui");
    let bin = ui.join("node_modules").join("vite").join("bin").join("vite.js");
    let (Some(root), true) = (jspath::realpath(&repo), ui.join("vite.config.ts").exists() && bin.exists()) else { return false };
    let held = [ui.as_path(), bin.as_path()].into_iter().all(|path| {
        let inside = path.to_str().and_then(jspath::realpath).map(|real| jspath::relative(Style::native(), &root, &real));
        inside.is_some_and(|rel| !rel.is_empty() && !rel.starts_with("..") && !jspath::is_absolute(Style::native(), &rel))
    });
    held
}

/// The Questions section's address: the Vite page, else the resident server's.
pub fn questions_url(dir: &str, env: &Env) -> String {
    if has_vite_ui(env) {
        let port = env.non_empty("KIT_VITE_PORT").and_then(|p| p.parse::<u64>().ok()).filter(|p| *p != 0).unwrap_or(VITE_PORT);
        return format!("http://{HOST}:{port}/questions");
    }
    let style = Style::native();
    let lease = jspath::join(style, &[&jspath::dirname(style, dir), "claude-kit-web", "server.json"]);
    let port = fs::read_to_string(lease).ok().and_then(|text| jsjson::parse(&text).ok()).and_then(|lease| lease.get("port").and_then(Value::as_u64));
    format!("http://{HOST}:{}/questions", port.unwrap_or(DEFAULT_PORT))
}

fn write_if_changed(file: &str, text: &str) -> io::Result<()> {
    match fs::read_to_string(file) {
        Ok(current) if current == text => Ok(()),
        _ => fs::write(file, text),
    }
}

/// Writes `index.html` and `data.js` where they differ.
pub fn write_page(dir: &str, env: &Env) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let url = questions_url(dir, env);
    let quoted = jstext::to_json(&Value::String(url.clone()));
    let style = Style::native();
    write_if_changed(&jspath::join(style, &[dir, "data.js"]), &format!("location.replace({quoted});\n"))?;
    let shell = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Your questions moved</title>\n<meta http-equiv=\"refresh\" content=\"0; url={url}\"></head>\n<body><p>Your questions and their answers are in the kit web UI: <a href=\"{url}\">{url}</a></p>\n<script>location.replace({quoted});</script></body></html>\n"
    );
    write_if_changed(&jspath::join(style, &[dir, "index.html"]), &shell)
}
