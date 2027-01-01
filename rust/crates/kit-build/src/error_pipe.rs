//! Cargo's error stream on its way through this program: every byte is passed on as it comes, and the lines that say where
//! the build is are told.
//!
//! The stream has no end of its own to wait for: something cargo started may hold it open long after cargo is gone. So this
//! program keeps a writing end too and, once cargo has ended, writes a mark into it. A pipe keeps its order, so all cargo
//! wrote has been passed on when the mark is read, however late a busy machine lets the reader run.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::output_watch::{Reader, Said};

const PART_BYTES: usize = 8192;

/// The two ends of a pipe, neither inherited by the programs this one starts.
#[cfg(windows)]
fn pipe() -> io::Result<(File, File)> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Pipes::CreatePipe;

    /// As the standard library's own pipes to a program: cargo seldom waits for the reader.
    const BUFFER_BYTES: u32 = 64 * 1024;
    let (mut from, mut to): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: both places live through the call; no security attributes are given.
    if unsafe { CreatePipe(&mut from, &mut to, std::ptr::null(), BUFFER_BYTES) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so both are open handles that nothing else owns.
    let owned = |handle: HANDLE| File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
    Ok((owned(from), owned(to)))
}

#[cfg(not(windows))]
fn pipe() -> io::Result<(File, File)> {
    use std::os::fd::OwnedFd;

    let (from, to) = io::pipe()?;
    Ok((File::from(OwnedFd::from(from)), File::from(OwnedFd::from(to))))
}

/// Bytes no program writes by chance.
fn new_mark() -> Vec<u8> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |at| at.as_nanos());
    format!("\0kit-build {} {since} end\0", std::process::id()).into_bytes()
}

/// How many bytes at the end of `held` may be the beginning of `mark`.
fn begun(held: &[u8], mark: &[u8]) -> usize {
    (1..mark.len()).rev().find(|count| held.ends_with(&mark[..*count])).unwrap_or(0)
}

/// Passes bytes on and tells what their lines say.
struct Passing<W> {
    to: W,
    said: Sender<Said>,
    reader: Reader,
    line: Vec<u8>,
}

impl<W: Write> Passing<W> {
    fn pass(&mut self, part: &[u8]) {
        if part.is_empty() {
            return;
        }
        // Nobody reads this command's errors any more; the build goes on.
        let _ = self.to.write_all(part).and_then(|()| self.to.flush());
        self.line.extend_from_slice(part);
        while let Some(end) = self.line.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.line.drain(..=end).collect();
            if let Some(what) = self.reader.said(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n'])) {
                let _ = self.said.send(what);
            }
        }
    }
}

/// Passes `from` on until it ends or `mark` is read, which is not passed on.
fn pass_on(mut from: impl Read, to: impl Write, mark: &[u8], said: Sender<Said>) {
    let mut passing = Passing { to, said, reader: Reader::default(), line: Vec::new() };
    let mut part = [0; PART_BYTES];
    let mut held: Vec<u8> = Vec::new();
    loop {
        let read = match from.read(&mut part) {
            Ok(read) if read > 0 => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            _ => return passing.pass(&held),
        };
        held.extend_from_slice(&part[..read]);
        if let Some(at) = held.windows(mark.len()).position(|bytes| bytes == mark) {
            return passing.pass(&held[..at]);
        }
        let sure = held.len() - begun(&held, mark);
        passing.pass(&held[..sure]);
        held.drain(..sure);
    }
}

/// The reading side of cargo's error stream.
pub struct Errors {
    /// `None` once the stream is over.
    said: Option<Receiver<Said>>,
    own_end: File,
    mark: Vec<u8>,
}

impl Errors {
    /// The stream to give cargo, and what reads it. All of it goes on to `to`.
    pub fn open(to: impl Write + Send + 'static) -> io::Result<(Stdio, Errors)> {
        let (from, own_end) = pipe()?;
        let stream = Stdio::from(own_end.try_clone()?);
        let (send, said) = mpsc::channel();
        let mark = new_mark();
        let awaited = mark.clone();
        thread::spawn(move || pass_on(from, to, &awaited, send));
        Ok((stream, Errors { said: Some(said), own_end, mark }))
    }

    /// What the next line says, waited for no longer than `wait`.
    pub fn next(&mut self, wait: Duration) -> Option<Said> {
        match self.said.as_ref().map(|said| said.recv_timeout(wait)) {
            Some(Ok(line)) => Some(line),
            Some(Err(RecvTimeoutError::Timeout)) => None,
            Some(Err(RecvTimeoutError::Disconnected)) => {
                self.said = None;
                None
            }
            None => {
                thread::sleep(wait);
                None
            }
        }
    }

    /// For a cargo that has ended: waits until all it wrote is passed on, and answers what was not told yet.
    pub fn rest(mut self) -> Vec<Said> {
        // Without a reader nothing is left to pass on, and the channel is closed.
        let _ = self.own_end.write_all(&self.mark);
        self.said.take().map_or_else(Vec::new, |said| said.iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    const MARK: &[u8] = b"\0end\0";
    /// How long the reader is held up; any limit on the wait for it would have to be longer.
    const STALL: Duration = Duration::from_millis(1500);

    struct Parts(Vec<&'static [u8]>);

    impl Read for Parts {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let part = self.0.remove(0);
            into[..part.len()].copy_from_slice(part);
            Ok(part.len())
        }
    }

    fn passed(parts: &[&'static [u8]]) -> (Vec<u8>, Vec<Said>) {
        let (send, said) = mpsc::channel();
        let mut out = Vec::new();
        pass_on(Parts(parts.to_vec()), &mut out, MARK, send);
        (out, said.iter().collect())
    }

    #[test]
    fn every_byte_is_passed_on_and_a_line_split_in_two_is_read_whole() {
        let (out, said) = passed(&[b"   Compi", b"ling a v1\r\n\xff\xfe no line", b" end"]);
        assert_eq!(out, b"   Compiling a v1\r\n\xff\xfe no line end");
        assert_eq!(said, [Said::Crate("a".into())]);
    }

    #[test]
    fn the_mark_ends_the_stream_and_bytes_like_its_beginning_do_not() {
        assert_eq!(passed(&[b"a\0e", b"nd", b"\0later"]).0, b"a", "split in three");
        assert_eq!(passed(&[b"a\0en", b"d of it\0", b"\0end\0"]).0, b"a\0end of it\0");
        assert_eq!(passed(&[b"a\0en"]).0, b"a\0en", "the stream ended by itself");
    }

    /// Writes as a starved reader does: the first bytes take longer than all that follows them.
    struct Stalled(Arc<Mutex<Vec<u8>>>);

    impl Write for Stalled {
        fn write(&mut self, part: &[u8]) -> io::Result<usize> {
            let is_first = self.0.lock().unwrap().is_empty();
            if is_first {
                thread::sleep(STALL);
            }
            self.0.lock().unwrap().extend_from_slice(part);
            Ok(part.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_last_lines_of_an_ended_cargo_arrive_however_late_the_reader_runs() {
        const WARNING: &[u8] = b"warning: unused import\n";
        const LAST: &[u8] = b"    Finished `test` profile [unoptimized + debuginfo] target(s) in 23.17s\n  Executable tests\\a.rs (a.exe)\n";
        let out = Arc::new(Mutex::new(Vec::new()));
        let (stream, errors) = Errors::open(Stalled(Arc::clone(&out))).unwrap();
        // A program cargo left running, which never closes the stream.
        let _left_open = stream;
        let mut cargo = errors.own_end.try_clone().unwrap();
        cargo.write_all(WARNING).unwrap();
        // The reader is in its first write by now.
        thread::sleep(STALL / 10);
        cargo.write_all(LAST).unwrap();
        assert_eq!(errors.rest(), [Said::Compiled]);
        assert_eq!(*out.lock().unwrap(), [WARNING, LAST].concat());
    }
}
