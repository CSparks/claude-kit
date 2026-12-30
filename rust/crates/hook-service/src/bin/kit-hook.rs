//! The program of a hook line: it reads the payload of one event on standard input, has the hook service judge it, and prints
//! what the host reads.
//!
//! ```text
//! kit-hook claude <event> [<part>/<of>]   a line of Claude Code (hooks/hooks.json)
//! kit-hook door SessionStart <part>/<of>  the lines of Claude Code that go with the door (hook_service::door::session)
//! kit-hook door wake
//! kit-hook loaded                         says at a session's start when its hooks module did not load (hook_service::loaded)
//! kit-hook <event> [<edition>]            a line of Codex (hooks/codex/hooks.json); the edition is what the shell of the line
//!                                         made of `$PSEdition`: a PowerShell names itself, any other shell leaves the word
//! kit-hook --publish <copy>               the link `current` beside this published copy leads to it from now on
//!                                         (scripts/runtime-publish.mjs)
//! ```

use std::io::{self, Read, Write};
use std::process::ExitCode;

use hook_core::Event;
use hook_service::claude::{self, Part, Printed};
use hook_service::codex;
use hook_service::door;
use hook_service::lease::Place;
use hook_service::loaded::{self, Timing, LOADED};
use kit_base::detached::pass_on_nothing;
use kit_base::published_link::point_at;
use kit_base::Env;

const EDITIONS: [&str; 2] = ["Desktop", "Core"];
const PUBLISH: &str = "--publish";
const CLAUDE: &str = "claude";

const DOOR: &str = "door";
const WAKE: &str = "wake";

enum Host {
    Claude(Part),
    Door(Part),
    Codex { in_powershell: bool },
}

fn asked(args: &[&str]) -> Option<(Host, Event)> {
    match args {
        [CLAUDE, event] => Some((Host::Claude(Part::WHOLE), Event::parse(event)?)),
        [CLAUDE, event, part] => Some((Host::Claude(Part::parse(part)?), Event::parse(event)?)),
        [DOOR, event, part] => Some((Host::Door(Part::parse(part)?), Event::parse(event).filter(|event| *event == Event::SessionStart)?)),
        [event, more @ ..] => Some((Host::Codex { in_powershell: more.first().is_some_and(|edition| EDITIONS.contains(edition)) }, Event::parse(event)?)),
        [] => None,
    }
}

fn failed(error: &io::Error) -> ExitCode {
    eprintln!("kit-hook: {error}");
    ExitCode::FAILURE
}

/// What did not come whole does not parse, and is judged as that.
fn payload() -> String {
    let mut raw = Vec::new();
    let _ = io::stdin().read_to_end(&mut raw);
    String::from_utf8_lossy(&raw).into_owned()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let [PUBLISH, copy] = args[..] {
        return point_at(copy).map_or_else(|error| failed(&error), |()| ExitCode::SUCCESS);
    }
    if args[..] == [LOADED] {
        let said = loaded::answer(&payload(), &Place::of(&Env::from_process()), &Timing::default());
        return said.map_or_else(|error| failed(&error), |stdout| print(&Printed { stdout, stderr: String::new() }));
    }
    if args[..] == [DOOR, WAKE] {
        pass_on_nothing();
        return print(&door::session::wake(&Env::from_process()));
    }
    let Some((host, event)) = asked(&args) else {
        eprintln!("usage: kit-hook claude <event> [<part>/<of>] | kit-hook door SessionStart <part>/<of> | kit-hook <event> [<edition>] | kit-hook loaded, the payload on standard input; kit-hook door wake");
        return ExitCode::FAILURE;
    };
    // An event may start the service, which lives on.
    pass_on_nothing();
    let (raw, env) = (payload(), Env::from_process());
    let printed = match host {
        Host::Claude(part) => claude::answer(event, part, &raw, &env),
        Host::Door(part) => door::session::start(part, &raw, &env),
        Host::Codex { in_powershell } => Printed { stdout: codex::answer(event, &raw, in_powershell, &env), stderr: String::new() },
    };
    print(&printed)
}

fn print(printed: &Printed) -> ExitCode {
    let _ = io::stderr().write_all(printed.stderr.as_bytes());
    match io::stdout().write_all(printed.stdout.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
