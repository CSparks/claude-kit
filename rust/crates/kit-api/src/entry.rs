//! The program of the launchers in `bin/`: its first word names the command.

use kit_service_link::front::Front;
use kit_store::command::MISUSED;

use crate::commands::COMMANDS;

pub fn main(args: Vec<String>) -> i32 {
    let mut words = args.into_iter();
    let name = words.next().unwrap_or_default();
    let Some(&(name, run)) = COMMANDS.iter().find(|(known, _)| *known == name) else {
        eprintln!("usage: kit <{}> …", COMMANDS.iter().map(|(known, _)| *known).collect::<Vec<_>>().join("|"));
        return MISUSED;
    };
    Front { name, run, tells: true }.main(words.collect())
}
