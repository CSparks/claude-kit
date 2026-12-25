//! `kit-sync-data --root <project>`: one sync of that project's store, started by the sync-data Stop hook. It ships
//! beside the service program.

use kit_base::clock::Clock;
use kit_base::Env;

fn main() {
    let mut args = std::env::args().skip(1);
    if let (Some("--root"), Some(root)) = (args.next().as_deref(), args.next()) {
        hook_sync_data::worker::run(&root, &Env::from_process(), Clock::system().now_ms);
    }
}
