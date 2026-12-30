//! Another program that listens on every address, always started from one place: a firewall rule belongs to a path, and a
//! test's own file has a new name at every run. Without the rule a test that needs it fails and names the command.
#![allow(dead_code)]

mod rule;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

const BUILT: &str = env!("CARGO_BIN_EXE_every-address-listener");

/// The one place, the same for every checkout and every build folder.
fn place() -> PathBuf {
    let Some(data) = std::env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows)) else { return BUILT.into() };
    PathBuf::from(data).join("claude-kit").join("every-address-listener.exe")
}

/// The program at its place, put there when it is not or is an older one.
fn installed() -> &'static PathBuf {
    static PLACE: OnceLock<PathBuf> = OnceLock::new();
    PLACE.get_or_init(|| {
        let place = place();
        let version = Command::new(&place).arg("version").output().map(|ran| String::from_utf8_lossy(&ran.stdout).trim().to_string());
        if !version.is_ok_and(|version| version == rule::VERSION) {
            std::fs::create_dir_all(place.parent().unwrap()).unwrap();
            kit_base::whole_write::write(&place, std::fs::read(BUILT).unwrap()).unwrap();
        }
        place
    })
}

pub struct Elsewhere {
    child: Child,
    said: BufReader<ChildStdout>,
}

impl Elsewhere {
    /// Listens on every address at `port`, `sharing` it or not; none when the system does not let it.
    pub fn at(port: u16, sharing: bool) -> Option<Elsewhere> {
        let how = if sharing { "sharing" } else { "plain" };
        let mut child = Command::new(installed()).args([how, &port.to_string()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let said = BufReader::new(child.stdout.take().unwrap());
        let mut other = Elsewhere { child, said };
        match other.line().as_str() {
            "listens" => Some(other),
            "refused" => None,
            _ => {
                let mut why = String::new();
                other.child.stderr.take().unwrap().read_to_string(&mut why).unwrap();
                panic!("{why}");
            }
        }
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.said.read_line(&mut line).unwrap();
        line.trim().to_string()
    }

    /// How many connections it got so far.
    pub fn connections(&mut self) -> usize {
        writeln!(self.child.stdin.as_mut().unwrap()).unwrap();
        self.line().parse().unwrap()
    }
}

impl Drop for Elsewhere {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
