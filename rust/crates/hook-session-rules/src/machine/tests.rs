use std::process::{Child, Command, Stdio};

use super::*;

/// Ended with the test, however it ends.
struct Mine(Child);

impl Drop for Mine {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn a_child() -> Mine {
    let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
    Mine(Command::new(program).args(args).env("CLAUDE_PID", "4242").stdout(Stdio::null()).spawn().expect("the child starts"))
}

#[test]
fn a_process_is_ended_only_with_the_start_time_and_name_read_for_it() {
    let mut child = a_child();
    let table = table().expect("a table");
    let mine = table.iter().find(|p| p.pid == child.0.id()).expect("the child is listed").clone();
    assert_eq!((mine.ppid, claude_of(mine.pid)), (std::process::id(), 4242));
    assert!(end(&Proc { started_ms: mine.started_ms - 1000.0, ..mine.clone() }).is_err());
    assert!(end(&Proc { name: "other.exe".into(), ..mine.clone() }).is_err());
    assert!(child.0.try_wait().expect("asked").is_none(), "a reused pid is left alone");
    assert!(end(table.iter().find(|p| p.pid == std::process::id()).expect("this test")).is_err());
    assert_eq!(end(&mine), Ok(true));
    child.0.wait().expect("ended");
}

#[test]
fn an_argument_with_a_space_is_quoted() {
    let args = ["C:\\A B\\python.exe", "-", ""];
    assert_eq!(command_line(args.iter().map(|a| (*a).into())), "\"C:\\A B\\python.exe\" - \"\"");
}

#[test]
fn the_shell_listing_gives_the_system_pids_of_parents() {
    let links = read_links("5 1 5 500 42\n6 5 5 600 42\n7 77 5 700 0\nend\n").expect("whole");
    let link = |pid, parent, claude| Link { pid, parent, session: 5, claude };
    assert_eq!(links, [link(500, 0, 42), link(600, 500, 42), link(700, 0, 0)]);
}

#[test]
fn a_listing_cut_off_or_not_understood_is_no_listing() {
    for listing in ["", "5 1 5 500 42\n", "5 1 5 500 42\n6 5 5", "end\n", "S 5 1 5 500 42\nend\n", "5 1 5 500\nend\n", "5 1 5 500 42\nend\n6 5 5 600 42\n"] {
        assert!(read_links(listing).is_err(), "{listing:?}");
    }
}

#[cfg(windows)]
#[test]
fn this_machines_shells_are_listed() {
    let env = Env::from_process();
    let links = shell_links(&env.temp_dir(), &env).expect("a Git Bash");
    assert!(!links.is_empty() && links.iter().all(|l| l.pid != 0 && l.session != 0), "{links:?}");
}
