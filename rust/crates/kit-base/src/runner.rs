//! Runs one program to its end or to a time limit, and on the limit stops it and its children. Arguments go through as
//! a list, `env` is the child's whole environment and no console window opens on Windows.

#[cfg(windows)]
mod job;

use std::io::{ErrorKind, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::env::Env;
use crate::start::hidden;

const POLL: Duration = Duration::from_millis(5);
/// How long the output of an ended tree is collected for.
const LAST_OUTPUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    pub program: &'a str,
    pub args: &'a [&'a str],
    pub cwd: &'a str,
    pub env: &'a Env,
    /// What the program reads; `None` gives it no input.
    pub stdin: Option<&'a [u8]>,
    /// How long it and its output may take; `None` waits for as long as it runs.
    pub limit_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The exit code, `None` when a signal ended it.
    Exited(Option<i32>),
    TimedOut,
    /// `ErrorKind::NotFound` for a program, or a folder, that is not there.
    NotStarted(ErrorKind),
}

#[derive(Clone, Debug)]
pub struct Ran {
    pub ending: Ending,
    /// What it wrote, up to the limit when it ran out of time.
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Ran {
    /// True for exit code 0.
    pub fn succeeded(&self) -> bool {
        self.ending == Ending::Exited(Some(0))
    }
}

/// One stream read on its own thread, readable before the stream ends.
struct Drain {
    bytes: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Drain {
    fn of(stream: Option<impl Read + Send + 'static>) -> Drain {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (send, ended) = mpsc::channel();
        let into = Arc::clone(&bytes);
        thread::spawn(move || {
            if let Some(mut stream) = stream {
                let mut part = [0; 8192];
                loop {
                    match stream.read(&mut part) {
                        Ok(0) => break,
                        Ok(n) => into.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(&part[..n]),
                        Err(error) if error.kind() == ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
            }
            // The receiver is gone when the limit passed first.
            let _ = send.send(());
        });
        Drain { bytes, ended }
    }

    /// False when the stream is still open at `deadline`: something the program started holds it.
    fn ends_by(&self, deadline: Option<Instant>) -> bool {
        match deadline {
            None => self.ended.recv().is_ok(),
            Some(deadline) => self.ended.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_ok(),
        }
    }

    fn take(self) -> Vec<u8> {
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn command(run: &Program, limited: bool) -> Command {
    let mut command = hidden(run.program);
    command.args(run.args).current_dir(run.cwd).env_clear().envs(run.env.iter());
    command.stdin(if run.stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    // A group of its own, so the limit can stop everything it starts.
    #[cfg(unix)]
    if limited {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = limited;
    command
}

/// What the limit ends a program's tree by.
#[cfg(windows)]
type Tree = Option<job::Job>;
#[cfg(not(windows))]
type Tree = ();

#[cfg(windows)]
fn adopt(child: &Child, limited: bool) -> Tree {
    limited.then(|| job::Job::adopt(child)).flatten()
}

#[cfg(not(windows))]
fn adopt(_child: &Child, _limited: bool) -> Tree {}

#[cfg(windows)]
fn stop_tree(child: &mut Child, tree: &Tree) {
    if let Some(job) = tree {
        job.end_with(child);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
fn stop_tree(child: &mut Child, _tree: &Tree) {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `kill` takes plain numbers; a negative pid names the group `command` made for this child.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The tree of a program its caller started without [`run_program`], so the caller can end all of it.
pub struct StartedTree(Tree);

impl StartedTree {
    /// Taken right after the start. Letting it go ends nothing, unless `ends_with_this_process` says so.
    pub fn of(child: &Child) -> StartedTree {
        StartedTree(adopt(child, true))
    }

    /// A tree that nothing the program starts can leave, so all of it can be named and ended.
    pub fn closed(child: &Child) -> StartedTree {
        #[cfg(windows)]
        return StartedTree(job::Job::closed(child));
        #[cfg(not(windows))]
        {
            let _ = child;
            StartedTree(())
        }
    }

    /// Ends `child` and all the tree holds but a shared compiler server, without waiting, and gives what was told to end.
    /// `None` when the system holds no tree.
    #[cfg(windows)]
    pub(crate) fn end_naming(&self, child: &Child) -> Option<Vec<crate::process_table::Row>> {
        self.0.as_ref().map(|job| job.end_naming(child))
    }

    /// Whether the system ends the tree when this process ends or lets it go; it does not from the start. Only Windows can.
    pub fn ends_with_this_process(&self, ends: bool) {
        #[cfg(windows)]
        if let Some(job) = &self.0 {
            job.ends_when_closed(ends);
        }
        #[cfg(not(windows))]
        let _ = ends;
    }

    /// Ends `child` and what it started, and waits for `child`.
    pub fn end(&self, child: &mut Child) {
        stop_tree(child, &self.0);
    }
}

fn exit_by(child: &mut Child, deadline: Option<Instant>) -> Option<ExitStatus> {
    let Some(deadline) = deadline else { return child.wait().ok() };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            _ => return None,
        }
    }
}

/// The start counts for `run.env`, one that failed too. The program ends at its own limit or at the end `run.env` sets
/// ([`Env::ending_by`]), whichever is first.
pub fn run_program(run: &Program) -> Ran {
    let nothing = |ending| Ran { ending, stdout: Vec::new(), stderr: Vec::new() };
    let now = Instant::now();
    if run.env.until().is_some_and(|until| until <= now) {
        return nothing(Ending::TimedOut);
    }
    run.env.count_start();
    let own = run.limit_ms.and_then(|ms| now.checked_add(Duration::from_millis(ms)));
    let deadline = [own, run.env.until()].into_iter().flatten().min();
    let mut child = match command(run, deadline.is_some()).spawn() {
        Ok(child) => child,
        Err(error) => return nothing(Ending::NotStarted(error.kind())),
    };
    let tree = adopt(&child, deadline.is_some());
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), run.stdin) {
        let input = input.to_vec();
        // A program may end without reading its input.
        thread::spawn(move || pipe.write_all(&input));
    }
    let ran = watched(child, &tree, deadline);
    run.env.note_program(run.program, run.args, now.elapsed().as_millis());
    ran
}

/// The program's output and how it ended, by `deadline` at the latest.
fn watched(mut child: Child, tree: &Tree, deadline: Option<Instant>) -> Ran {
    let (stdout, stderr) = (Drain::of(child.stdout.take()), Drain::of(child.stderr.take()));
    // The streams end when the program does, so waiting on them first leaves the exit little to be polled for.
    let drained = stdout.ends_by(deadline) && stderr.ends_by(deadline);
    let ending = match exit_by(&mut child, deadline) {
        Some(status) if drained => Ending::Exited(status.code()),
        _ => {
            stop_tree(&mut child, tree);
            // With the tree gone the streams end, and their reading threads with them.
            let last = Some(Instant::now() + LAST_OUTPUT);
            stdout.ends_by(last);
            stderr.ends_by(last);
            Ending::TimedOut
        }
    };
    Ran { ending, stdout: stdout.take(), stderr: stderr.take() }
}
