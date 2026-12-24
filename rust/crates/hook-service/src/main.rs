use std::process::ExitCode;

use hook_service::lease::Place;
use hook_service::{resident, start, times};
use kit_base::Env;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = Env::from_process();
    if args.iter().any(|arg| arg == "--times") {
        print!("{}", times::printed(&Place::of(&env).times()));
        return ExitCode::SUCCESS;
    }
    let root = args.iter().position(|arg| arg == "--root").and_then(|at| args.get(at + 1));
    let Some(root) = root else {
        eprintln!("usage: hook-service --root <kit folder> [--start] | hook-service --times");
        return ExitCode::from(2);
    };
    let done = if args.iter().any(|arg| arg == "--start") { start::start(root, &env) } else { resident::run(root, &env) };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hook-service: {error}");
            ExitCode::FAILURE
        }
    }
}
