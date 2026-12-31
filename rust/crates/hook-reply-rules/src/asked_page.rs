//! The kit's web page as the hooks know it: its files, its address, and the old static question page, kept as a forwarder to
//! its Questions section.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kit_base::jspath::{self, Style};
use kit_base::jsjson;
use kit_base::jstext;
use kit_base::local_files;
use kit_base::served_mark::claude_home;
use kit_base::Env;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DEFAULT_PORT: u64 = 4319;
/// Where the publisher puts the built page inside a copy of the kit.
const BUILT_PAGE: &str = "web-page";
const HOST: &str = "127.0.0.1";
const WEB_DIR: &str = "claude-kit-web";
const LEASE: &str = "server.json";

/// The files of the kit's web page that its server and the hooks share.
pub fn web_dir(env: &Env) -> PathBuf {
    Path::new(&claude_home(env)).join(WEB_DIR)
}

/// Names the process that has the page's port.
pub fn server_lease(env: &Env) -> PathBuf {
    web_dir(env).join(LEASE)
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

/// The Questions section's address: that of the page's server, by its lease beside the folder of questions.
pub fn questions_address(dir: &str) -> String {
    let style = Style::native();
    let lease = jspath::join(style, &[&jspath::dirname(style, dir), WEB_DIR, LEASE]);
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
pub fn write_forwarder(dir: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let url = questions_address(dir);
    let quoted = jstext::to_json(&Value::String(url.clone()));
    let style = Style::native();
    write_if_changed(&jspath::join(style, &[dir, "data.js"]), &format!("location.replace({quoted});\n"))?;
    let shell = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Your questions moved</title>\n<meta http-equiv=\"refresh\" content=\"0; url={url}\"></head>\n<body><p>Your questions and their answers are in the kit web UI: <a href=\"{url}\">{url}</a></p>\n<script>location.replace({quoted});</script></body></html>\n"
    );
    write_if_changed(&jspath::join(style, &[dir, "index.html"]), &shell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn the_forwarder_leads_to_the_port_of_the_lease_or_the_usual_one() {
        let home = TempDir::new("asked-page");
        let dir = home.path("claude-kit-asked");
        let forwards = |port: u64| {
            write_forwarder(&dir).unwrap();
            let address = format!("http://127.0.0.1:{port}/questions");
            assert_eq!(questions_address(&dir), address);
            ["data.js", "index.html"].iter().all(|file| fs::read_to_string(home.path(&format!("claude-kit-asked/{file}"))).unwrap().contains(&address))
        };
        assert!(forwards(DEFAULT_PORT));
        home.write(&format!("{WEB_DIR}/{LEASE}"), "{ \"pid\": 1, \"port\": 4400 }");
        assert!(forwards(4400));
    }
}
