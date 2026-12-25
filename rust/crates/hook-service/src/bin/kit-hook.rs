//! The program of a Codex hook line (hooks/codex/hooks.json): `kit-hook <event> [<edition>]` reads the payload on standard
//! input, has the hook service judge it, and prints what Codex reads. The edition is what the shell of the line made of
//! `$PSEdition`: a PowerShell names itself, any other shell leaves the word.

use std::io::{self, Read, Write};
use std::process::ExitCode;

use hook_core::Event;
use hook_service::codex::answer;
use hook_service::current::point_at;
use kit_base::detached::pass_on_nothing;
use kit_base::Env;

const EDITIONS: [&str; 2] = ["Desktop", "Core"];
/// `--publish <copy>`: the link `current` beside this published copy leads to it from now on (scripts/runtime-publish.mjs).
const PUBLISH: &str = "--publish";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, copy] = args.as_slice() {
        if mode == PUBLISH {
            return point_at(copy).map_or_else(
                |error| {
                    eprintln!("kit-hook: {error}");
                    ExitCode::FAILURE
                },
                |()| ExitCode::SUCCESS,
            );
        }
    }
    let Some(event) = args.first().and_then(|name| Event::parse(name)) else {
        eprintln!("usage: kit-hook <event> [<edition>], the payload on standard input");
        return ExitCode::from(1);
    };
    let in_powershell = args.get(1).is_some_and(|edition| EDITIONS.contains(&edition.as_str()));
    // An event may start the service, which lives on.
    pass_on_nothing();
    let mut raw = Vec::new();
    // What did not come whole does not parse, and is judged as that.
    let _ = io::stdin().read_to_end(&mut raw);
    let printed = answer(event, &String::from_utf8_lossy(&raw), in_powershell, &Env::from_process());
    match io::stdout().write_all(printed.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
