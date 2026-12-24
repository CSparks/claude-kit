use std::process::ExitCode;

use hook_service::{resident, start};
use kit_base::Env;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = args.iter().position(|arg| arg == "--root").and_then(|at| args.get(at + 1));
    let Some(root) = root else {
        eprintln!("usage: hook-service --root <kit folder> [--start]");
        return ExitCode::from(2);
    };
    let env = Env::from_process();
    let done = if args.iter().any(|arg| arg == "--start") { start::start(root, &env) } else { resident::run(root, &env) };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hook-service: {error}");
            ExitCode::FAILURE
        }
    }
}
