use std::process::ExitCode;

use hook_service::lease::Place;
use hook_service::{door, once, published_wiring, resident, start, times};
use kit_base::Env;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = Env::from_process();
    if args.iter().any(|arg| arg == "--times") {
        print!("{}", times::printed(&Place::of(&env).times()));
        return ExitCode::SUCCESS;
    }
    let folder_of = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1));
    if let Some(tree) = folder_of(published_wiring::WIRING) {
        let faults = published_wiring::faults(tree);
        for fault in &faults {
            println!("{fault}");
        }
        return if faults.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let Some(root) = folder_of("--root") else {
        eprintln!("usage: hook-service --root <kit folder> [--start | --restart | --answer | --door] | hook-service --times | hook-service --wiring <tree>");
        return ExitCode::from(2);
    };
    let asked = |mode: &str| args.iter().any(|arg| arg == mode);
    let done = if asked("--start") {
        start::start(root, &env)
    } else if asked("--restart") {
        start::restart(root, &env)
    } else if asked("--answer") {
        once::answer(root, &env)
    } else if asked(door::DOOR) {
        door::run(root, &env, asked(start::TAKE_OVER))
    } else {
        resident::run(root, &env, asked(start::TAKE_OVER))
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hook-service: {error}");
            ExitCode::FAILURE
        }
    }
}
