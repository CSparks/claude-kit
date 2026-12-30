//! The old static question page, kept as a forwarder to the web UI's Questions section (hooks/lib/asked-page.mjs).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kit_base::jspath::{self, Style};
use kit_base::jsjson;
use kit_base::jstext;
use kit_base::local_files;
use kit_base::runtime_path::runtime_root;
use kit_base::served_mark::claude_home;
use kit_base::Env;
use kit_store::kit_checkout::is_kit_checkout;
pub use kit_store::registry::kit_repo;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DEFAULT_PORT: u64 = 4319;
const VITE_PORT: u16 = 5173;
/// Where the publisher puts the built page inside a copy of the kit.
const BUILT_PAGE: &str = "web-page";
pub const HOST: &str = "127.0.0.1";

pub fn vite_port(env: &Env) -> u16 {
    env.non_empty("KIT_VITE_PORT").and_then(|port| port.parse().ok()).filter(|port| *port != 0).unwrap_or(VITE_PORT)
}

/// The page's folder and its server's program, when the named kit checkout has both inside its own real path.
pub fn vite_ui(env: &Env) -> Option<(PathBuf, PathBuf)> {
    let repo = kit_repo(env).filter(|repo| is_kit_checkout(Path::new(repo)))?;
    let ui = Path::new(&repo).join("ui");
    let bin = ui.join("node_modules").join("vite").join("bin").join("vite.js");
    let root = jspath::realpath(&repo).filter(|_| ui.join("vite.config.ts").exists() && bin.exists())?;
    let held = [&ui, &bin].into_iter().all(|path| {
        let inside = path.to_str().and_then(jspath::realpath).map(|real| jspath::relative(Style::native(), &root, &real));
        inside.is_some_and(|rel| !rel.is_empty() && !rel.starts_with("..") && !jspath::is_absolute(Style::native(), &rel))
    });
    held.then_some((ui, bin))
}

/// The files of the kit's web page that its server and the hooks share.
pub fn web_dir(env: &Env) -> PathBuf {
    Path::new(&claude_home(env)).join("claude-kit-web")
}

/// Names the process that has the page's port.
pub fn server_lease(env: &Env) -> PathBuf {
    web_dir(env).join("server.json")
}

/// Names the program that keeps the page from its port, while one does ([`PageWait`]).
pub fn wait_file(env: &Env) -> PathBuf {
    web_dir(env).join("page-wait.json")
}

/// Another program has the port of the published page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageWait {
    pub port: u16,
    /// The program that has it, and its process.
    pub program: String,
    pub pid: u32,
    pub why: String,
    /// The service that waits. The note of one that is gone says nothing.
    pub by: u32,
}

impl PageWait {
    pub fn read(env: &Env) -> Option<PageWait> {
        serde_json::from_slice(&fs::read(wait_file(env)).ok()?).ok()
    }

    pub fn line(&self) -> String {
        format!("the kit's web page waits for port {}, held by {} (process {}): {}", self.port, self.program, self.pid, self.why)
    }
}

/// The built page of a kit folder, which the hook service of that copy serves; none in a checkout.
pub fn built_page(kit_root: &str) -> Option<String> {
    let page = jspath::join(Style::native(), &[kit_root, BUILT_PAGE]);
    local_files::is_file(&jspath::join(Style::native(), &[&page, "index.html"])).then_some(page)
}

/// True when the published copy in use brings its page: then no other server is started or named.
pub fn is_page_published(env: &Env) -> bool {
    built_page(&jspath::join(Style::native(), &[&runtime_root(env), "current"])).is_some()
}

/// The Questions section's address: the Vite page while the published copy brings none, else the resident server's.
pub fn questions_url(dir: &str, env: &Env) -> String {
    if !is_page_published(env) && vite_ui(env).is_some() {
        return format!("http://{HOST}:{}/questions", vite_port(env));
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
