//! Writes a file whole: the text goes beside it and is renamed into its place, so a reader finds the old file or the new
//! one, never an emptied or half-written one.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

/// Windows refuses a rename onto a file another process holds without sharing it; it is tried this often.
const TRIES: usize = 10;
const PAUSE: Duration = Duration::from_millis(20);

pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    static WRITTEN: AtomicU32 = AtomicU32::new(0);
    let path = path.as_ref();
    let name = path.file_name().ok_or_else(|| io::Error::other("the path names no file"))?.to_string_lossy();
    let beside = path.with_file_name(format!(".{name}.{}-{}.tmp", std::process::id(), WRITTEN.fetch_add(1, Ordering::Relaxed)));
    fs::write(&beside, bytes)?;
    let mut placed = fs::rename(&beside, path);
    for _ in 1..TRIES {
        if placed.is_ok() {
            break;
        }
        thread::sleep(PAUSE);
        placed = fs::rename(&beside, path);
    }
    placed.inspect_err(|_| drop(fs::remove_file(&beside)))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_reader_never_sees_the_file_emptied_and_nothing_is_left_beside_it() {
        let dir = std::env::temp_dir().join(format!("whole-write-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("anchor.md");
        let text = "line\n".repeat(20_000);
        super::write(&file, &text).unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    // Windows may refuse the open while the name changes hands; a read that happens is whole.
                    if let Ok(seen) = fs::read(&file) {
                        assert_eq!(seen.len(), text.len());
                    }
                }
            });
            let written: Vec<_> = (0..100).map(|_| super::write(&file, &text)).collect();
            done.store(true, Ordering::Relaxed);
            assert!(written.iter().all(Result::is_ok), "{written:?}");
        });
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
