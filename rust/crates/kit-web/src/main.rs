//! Serves the kit's web page by itself, for a test and a look at a page that is being changed:
//! `kit-web <kit folder> [<page folder>]`, on the port `KIT_SERVER_PORT` names. It ends with its console.

use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use kit_base::Env;
use kit_store::js::iso_string;
use kit_web::{Settings, Web, PORT};

fn serve(kit_root: String, page: Option<String>) -> std::io::Result<()> {
    let env = Env::from_process();
    let port = env.non_empty("KIT_SERVER_PORT").and_then(|port| port.parse().ok()).unwrap_or(PORT);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let _watch = kit_cache_watch::start(&env, &kit_root);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64);
    let port = listener.local_addr()?.port();
    let _web = Web::start(Settings { env, kit_root, page, started_at: iso_string(now) }, listener)?;
    println!("listening on http://127.0.0.1:{port}");
    loop {
        std::thread::park();
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(kit_root) = args.next() else {
        eprintln!("kit-web <kit folder> [<page folder>]");
        return ExitCode::from(2);
    };
    match serve(kit_root, args.next()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("kit-web: {why}");
            ExitCode::FAILURE
        }
    }
}
