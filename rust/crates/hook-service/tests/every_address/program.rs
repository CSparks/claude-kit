//! Another program that listens on every address of the machine, for the tests of the door's port:
//! `every-address-listener <plain|sharing> <port>`. It says `listens` or `refused`, then the number of connections it got for
//! every line it reads, and ends with its input. Without a firewall rule for its own path it listens nowhere and says so, as
//! Windows would ask the user.

mod rule;
#[cfg(windows)]
#[path = "../doors/sharing.rs"]
mod sharing;

use std::io::{stdin, BufRead};
use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// A connection that was made before the question is counted within this.
const SETTLE: Duration = Duration::from_millis(200);

fn listener(how: &str, port: u16) -> Option<TcpListener> {
    #[cfg(windows)]
    if how == "sharing" {
        return sharing::shared(Ipv4Addr::UNSPECIFIED.octets(), port);
    }
    TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).ok().filter(|_| how == "plain")
}

fn listen(how: &str, port: u16) {
    static GOT: AtomicUsize = AtomicUsize::new(0);
    let Some(listener) = listener(how, port) else { return println!("refused") };
    std::thread::spawn(move || {
        for _ in listener.incoming().flatten() {
            GOT.fetch_add(1, Ordering::SeqCst);
        }
    });
    println!("listens");
    for _ in stdin().lock().lines().map_while(Result::ok) {
        std::thread::sleep(SETTLE);
        println!("{}", GOT.load(Ordering::SeqCst));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let own = std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["version"] => println!("{}", rule::VERSION),
        [_, _] if !rule::is_there(&own) => {
            eprintln!("Windows has no firewall rule for {own}, and would ask the user. An administrator adds it once, in PowerShell:\n{}", rule::command(&own));
            return ExitCode::from(rule::NO_RULE);
        }
        [how, port] => listen(how, port.parse().unwrap_or_default()),
        _ => return ExitCode::from(2),
    }
    ExitCode::SUCCESS
}
