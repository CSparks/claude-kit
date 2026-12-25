//! The move of the branch with `git reset --keep`, which refuses on an uncommitted edit, and what that command does not
//! look after: an ignored file where the new commit has one, and a line appended to a log while the files are written.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use crate::git::{failed, Failure, Repo};
use crate::unfinished::none_open;

/// The paths two commits differ in, each with git's letter for how.
fn changes(repo: &Repo, from: &str, to: &str) -> Result<Vec<(String, String)>, Failure> {
    let listed = repo.need(&["diff-tree", "-r", "--no-renames", "--name-status", "-z", from, to])?;
    let mut fields = listed.split_terminator('\0').map(str::to_string);
    Ok(std::iter::from_fn(|| fields.next().zip(fields.next())).collect())
}

/// The files here that git does not track and an added path would replace: at the path, or where it needs a folder.
fn in_the_way(root: &str, changes: &[(String, String)]) -> Vec<String> {
    let goes = |path: &Path| changes.iter().any(|(how, gone)| how == "D" && path.to_string_lossy().replace('\\', "/").eq_ignore_ascii_case(gone));
    let blocks = |path: &Path, added: &Path| Path::new(root).join(path).symlink_metadata().is_ok_and(|meta| path == added || !meta.is_dir());
    let added = changes.iter().filter(|(how, _)| how == "A").map(|(_, path)| Path::new(path));
    let mut found: Vec<String> = added
        .filter_map(|added| added.ancestors().filter(|path| *path != Path::new("")).find(|path| blocks(path, added) && !goes(path)))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    found.dedup();
    found
}

/// A log held open and read to its end. git puts a new file in its place, so what is appended to this one until then can
/// still be read here.
struct Log {
    path: String,
    file: File,
}

fn hold(path: String) -> std::io::Result<Option<Log>> {
    match File::open(&path) {
        Ok(mut file) => file.read_to_end(&mut Vec::new()).map(|_| Some(Log { path, file })),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl Log {
    /// Appends the lines that came since `hold` and are not in the file that stands there now.
    fn put_back(mut self) -> Result<(), Failure> {
        let mut late = Vec::new();
        let put = self.file.read_to_end(&mut late).and_then(|_| {
            let now = fs::read(&self.path).or_else(|error| if error.kind() == ErrorKind::NotFound { Ok(Vec::new()) } else { Err(error) })?;
            let gone = late.split(|b| *b == b'\n').filter(|line| !line.is_empty() && !now.split(|b| *b == b'\n').any(|there| there == *line));
            let mut lines: Vec<u8> = gone.flat_map(|line| [line, b"\n"].concat()).collect();
            if lines.is_empty() {
                return Ok(());
            }
            if now.last().is_some_and(|last| *last != b'\n') {
                lines.insert(0, b'\n');
            }
            OpenOptions::new().append(true).create(true).open(&self.path)?.write_all(&lines)
        });
        put.map_err(|error| failed("lost", format!("lines appended to {} during the move could not be put back ({error}): {}", self.path, String::from_utf8_lossy(&late))))
    }
}

/// Moves the branch and the files from the commit `from` to `to`, or leaves both.
pub fn move_branch(repo: &Repo, from: &str, to: &str) -> Result<(), Failure> {
    let changes = changes(repo, from, to)?;
    let files = in_the_way(repo.root, &changes);
    if !files.is_empty() {
        return Err(Failure { kind: "in-the-way", files, error: "the incoming commits have files where files lie here that git does not track".to_string() });
    }
    let logs = changes.into_iter().filter(|(_, path)| path.ends_with(".jsonl")).filter_map(|(_, path)| hold(format!("{}/{path}", repo.root)).transpose());
    let logs = logs.collect::<Result<Vec<Log>, _>>().map_err(|error| failed("blocked", format!("a log cannot be read: {error}")))?;
    none_open(repo)?;
    let moved = repo.run(&["reset", "--keep", to]);
    // Each log is seen to, also after one that failed.
    let put_back: Vec<_> = logs.into_iter().map(Log::put_back).collect();
    put_back.into_iter().collect::<Result<(), _>>()?;
    if moved.code == 0 { Ok(()) } else { Err(failed("blocked", format!("an incoming file overlaps an uncommitted edit: {}", moved.err))) }
}
