//! The small files of the service's folder: written so that a power cut leaves the old or the new one, read so that a damaged
//! one counts as missing, and moved out of the way when something of another kind stands in their place.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};

use kit_base::{jstext, whole_write};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
}

/// The JSON object `file` holds; `None` when there is none, or a damaged one.
pub fn read_object(file: &str) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok().filter(Value::is_object)
}

/// Replaces `file` in one step: no reader finds half of it, and its content is on the disk before its name is.
pub fn replace(file: &str, value: &Value) -> io::Result<()> {
    let temp = format!("{file}.{}.tmp", std::process::id());
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut open = options.open(&temp)?;
    open.write_all(jstext::to_json(value).as_bytes())?;
    open.sync_all()?;
    drop(open);
    whole_write::place(&temp, file)
}

/// The lines of a log; one that is no text is given as far as it is.
pub fn lines_of(file: &str) -> impl Iterator<Item = String> {
    let lines = File::open(file).ok().map(|open| BufReader::new(open).split(b'\n').map_while(Result::ok));
    lines.into_iter().flatten().map(|line| String::from_utf8_lossy(&line).into_owned())
}

/// Renames what stands at `path` when it is not of the `kind` that belongs there, and gives its new name.
pub fn set_aside(path: &str, kind: Kind) -> Option<String> {
    let found = fs::symlink_metadata(path).ok()?;
    if found.is_dir() == (kind == Kind::Folder) {
        return None;
    }
    let aside = (0..).map(|number| format!("{path}.damaged-{number}")).find(|name| fs::symlink_metadata(name).is_err())?;
    fs::rename(path, &aside).ok().map(|()| aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use serde_json::json;

    #[test]
    fn a_damaged_file_is_no_object_and_is_replaced_whole() {
        let dir = TempDir::new("files");
        let file = dir.path("one.json");
        for damaged in ["", "\0\0\0\0", "{\"a\":", "null", "7"] {
            dir.write("one.json", damaged);
            assert_eq!(read_object(&file), None, "{damaged:?}");
        }
        replace(&file, &json!({ "a": 1 })).unwrap();
        assert_eq!(read_object(&file), Some(json!({ "a": 1 })));
        assert_eq!(fs::read_dir(dir.path(".")).unwrap().count(), 1, "nothing is left beside it");
    }

    /// As a virus scanner holds what was just written.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_for_a_moment_is_replaced_all_the_same() {
        use std::os::windows::fs::OpenOptionsExt;
        const NOT_SHARED: u32 = 0;
        let dir = TempDir::new("files");
        let file = dir.write("one.json", "{}");
        let held = OpenOptions::new().read(true).share_mode(NOT_SHARED).open(&file).unwrap();
        assert!(fs::rename(dir.write("other", ""), &file).is_err(), "one try is not enough");
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(held);
        });
        replace(&file, &json!({ "a": 1 })).unwrap();
        holder.join().unwrap();
        assert_eq!(read_object(&file), Some(json!({ "a": 1 })));
    }

    #[test]
    fn only_what_is_of_another_kind_is_set_aside() {
        let dir = TempDir::new("files");
        let file = dir.write("file", "x");
        fs::create_dir_all(dir.path("folder/inside")).unwrap();
        assert_eq!((set_aside(&file, Kind::File), set_aside(&dir.path("folder"), Kind::Folder), set_aside(&dir.path("none"), Kind::File)), (None, None, None));
        dir.write("folder.damaged-0", "of an earlier time");
        assert!(set_aside(&dir.path("folder"), Kind::File).unwrap().ends_with("folder.damaged-1"));
        assert!(fs::exists(dir.path("folder.damaged-1/inside")).unwrap() && !fs::exists(dir.path("folder")).unwrap());
    }

    #[test]
    fn a_damaged_line_does_not_hide_the_later_ones() {
        let dir = TempDir::new("files");
        fs::write(dir.path("log"), b"one\n\xff\xfe\0\nthree\n").unwrap();
        let lines: Vec<String> = lines_of(&dir.path("log")).collect();
        assert_eq!((lines.len(), lines[0].as_str(), lines[2].as_str()), (3, "one", "three"));
        assert_eq!(lines_of(&dir.path("none")).count(), 0);
    }
}
