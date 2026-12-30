//! The page while the hook service serves it: one process of the machine has the port, and a lease names it. It never fails
//! the service. A port that another process has is tried again at the next look.

use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use hook_reply_rules::asked_page::{built_page, server_lease};
use kit_base::iso_time::iso_string;
use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_copy_name;
use kit_base::{jsjson, local_files, whole_write, Env};
use kit_store::cache::db_path;
use serde_json::{json, Value};

use crate::{now_ms, Settings, Web, PORT};

pub struct Resident {
    env: Env,
    kit_root: String,
    page: String,
    port: u16,
    started_at: String,
    lease: PathBuf,
    web: Option<Arc<Web>>,
}

impl Resident {
    /// None unless `kit_root` is a published copy with a built page: a checkout never holds the machine's port.
    pub fn of(env: &Env, kit_root: &str) -> Option<Resident> {
        let page = built_page(kit_root).filter(|_| is_sealed_copy_name(jspath::basename(Style::native(), kit_root)))?;
        Some(Resident {
            env: env.clone(),
            kit_root: kit_root.to_string(),
            page,
            port: env.non_empty("KIT_SERVER_PORT").and_then(|port| port.parse().ok()).unwrap_or(PORT),
            started_at: iso_string(now_ms()),
            lease: server_lease(env),
            web: None,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Takes the port when it has none and the port is free. True when it has the port.
    pub fn look(&mut self) -> bool {
        if self.web.is_none() {
            self.web = self.start().ok();
        }
        self.web.is_some()
    }

    fn start(&self) -> std::io::Result<Arc<Web>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, self.port))?;
        let port = listener.local_addr()?.port();
        let settings = Settings { env: self.env.clone(), kit_root: self.kit_root.clone(), page: Some(self.page.clone()), started_at: self.started_at.clone() };
        let web = Web::start(settings, listener)?;
        let lease = json!({ "pid": std::process::id(), "port": port, "root": self.kit_root, "dbPath": db_path(&self.env), "startedAt": self.started_at });
        // Without it the page still stands on its known port.
        let _ = self.lease.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| whole_write::write(&self.lease, lease.to_string()));
        Ok(web)
    }

    /// How long ago a page asked for something; none while another process has the port.
    pub fn quiet_for(&self) -> Option<Duration> {
        self.web.as_ref().map(|web| web.quiet_for())
    }

    fn is_own_lease(&self) -> bool {
        let text = self.lease.to_str().and_then(|path| local_files::read_text(path).ok());
        let lease = text.and_then(|text| jsjson::parse(&text).ok());
        lease.is_some_and(|lease| lease.get("pid").and_then(Value::as_u64) == Some(std::process::id().into()))
    }

    /// Gives the port back, so that the next service can take it while this one ends its calls.
    pub fn leave(self) {
        let Some(web) = &self.web else { return };
        if self.is_own_lease() {
            let _ = std::fs::remove_file(&self.lease);
        }
        web.leave();
    }
}
