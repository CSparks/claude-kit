//! Where the links on the way to a local path lead, asked link by link: following one that names a share would reach the
//! other machine. A target is judged as any other path is, and whatever cannot be told is a refusal.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::judged;
use crate::jspath::{self, Style};

/// How many links the system follows on one path.
const MOST_LINKS: usize = if cfg!(windows) {
    63
} else if cfg!(target_os = "macos") {
    32
} else {
    40
};
/// How long a folder counts as walked: the paths one check opens share most of their folders.
const REMEMBERED: Duration = Duration::from_secs(1);
/// The spellings Windows gives a link's target in.
const TARGET_PREFIXES: [&str; 2] = [r"\\?\", r"\??\"];

/// What stands at one part of a path.
enum Found {
    /// With its target as the system tells it.
    Link(String),
    Other,
}

type Look<'a> = &'a dyn Fn(&str) -> io::Result<Found>;

fn refusal(text: String) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, text)
}

/// Whether `..` follows a name: where that leads depends on the name being a link itself.
fn climbs_after_a_name(target: &str, style: Style) -> bool {
    let mut parts = target.split(|c| c == style.sep() || c == '/').skip_while(|part| matches!(*part, "" | "." | ".."));
    parts.any(|part| part == "..")
}

/// The full path a link in `folder` with the target `raw` leads to; None for one that is refused.
fn target_of(raw: &str, folder: &str, style: Style) -> Option<String> {
    let of_a_drive = |prefix: &&str| raw.strip_prefix(*prefix).filter(|rest| super::is_local(rest, Style::Win32));
    let raw = TARGET_PREFIXES.iter().filter(|_| style == Style::Win32).find_map(of_a_drive).unwrap_or(raw);
    if climbs_after_a_name(raw, style) {
        return None;
    }
    judged(raw, folder, style)
}

/// Walks `path`, a full one, link by link by what `look` finds, and gives the path the links lead to. Without `last` a link
/// that the path is itself is left alone. What does not exist ends the walk: nothing is followed from it.
fn walk(path: &str, last: bool, style: Style, look: Look) -> io::Result<String> {
    let mut path = path.to_string();
    for _ in 0..=MOST_LINKS {
        let Some(next) = past_first_link(&path, last, style, look)? else { return Ok(path) };
        path = next;
    }
    Err(refusal(format!("{path}: more links than the system follows")))
}

/// `path` with its first link replaced by what the link names; None when it goes through none.
fn past_first_link(path: &str, last: bool, style: Style, look: Look) -> io::Result<Option<String>> {
    let root = jspath::root_len(style, path);
    let ends = path[root..].match_indices(style.sep()).map(|(at, _)| root + at).chain([path.len()]);
    for end in ends.filter(|end| *end > root && (last || *end < path.len())) {
        let part = &path[..end];
        match look(part) {
            Ok(Found::Other) => {}
            Ok(Found::Link(raw)) => {
                let target = target_of(&raw, &jspath::dirname(style, part), style);
                let target = target.ok_or_else(|| refusal(format!("{part} is a link to {raw}, which is not followed")))?;
                return Ok(Some(format!("{}{}", target.trim_end_matches(style.sep()), &path[end..])));
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(why) => return Err(why),
        }
    }
    Ok(None)
}

/// Folders found to be no link, and since when any is held; all are forgotten at once.
struct Walked {
    since: Instant,
    folders: HashSet<String>,
}

static WALKED: LazyLock<Mutex<Walked>> = LazyLock::new(|| Mutex::new(Walked { since: Instant::now(), folders: HashSet::new() }));

/// The folders that still count as walked.
fn walked() -> MutexGuard<'static, Walked> {
    let mut walked = WALKED.lock().unwrap_or_else(PoisonError::into_inner);
    if walked.since.elapsed() >= REMEMBERED {
        *walked = Walked { since: Instant::now(), folders: HashSet::new() };
    }
    walked
}

/// What the disk holds at `part`.
fn look(part: &str) -> io::Result<Found> {
    if walked().folders.contains(part) {
        return Ok(Found::Other);
    }
    let found = fs::symlink_metadata(part)?;
    if found.file_type().is_symlink() {
        let target = fs::read_link(part)?;
        return target.to_str().map(|target| Found::Link(target.to_string())).ok_or_else(|| refusal(format!("{part} is a link whose target is no text")));
    }
    if found.is_dir() {
        walked().folders.insert(part.to_string());
    }
    Ok(Found::Other)
}

/// `path` with its links replaced by what they name; an error when one is refused or cannot be told.
pub fn followed(path: &str, last: bool) -> io::Result<String> {
    super::WALKS.set(super::WALKS.get().wrapping_add(1));
    walk(path, last, Style::native(), &look)
}

/// An error when a link on the way to `path` is refused or cannot be told.
pub fn check(path: &str, last: bool) -> io::Result<()> {
    followed(path, last).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walk over a disk with the links given; a part that ends in `none` does not exist, one in `locked` cannot be read.
    fn walked(links: &[(&str, &str)], path: &str, last: bool, style: Style) -> io::Result<String> {
        walk(path, last, style, &|part| {
            if part.ends_with("none") {
                return Err(io::ErrorKind::NotFound.into());
            }
            if part.ends_with("locked") {
                return Err(io::ErrorKind::Other.into());
            }
            Ok(links.iter().find(|(link, _)| *link == part).map_or(Found::Other, |(_, target)| Found::Link(target.to_string())))
        })
    }

    #[test]
    fn a_target_is_judged_as_any_other_path() {
        for (raw, full) in [(r"\??\D:\b", r"D:\b"), (r"\\?\D:\b", r"D:\b"), (r"..\b", r"C:\b"), (r"..\..\b", r"C:\b"), (r"D:\b", r"D:\b"), ("b", r"C:\a\b")] {
            assert_eq!(target_of(raw, r"C:\a", Style::Win32).as_deref(), Some(full), "{raw}");
        }
        for raw in [
            r"\\host\share", r"\??\UNC\host\share", r"\\?\UNC\host\share", r"\??\Volume{1}\b", r"\??\D:\con", r"\Device\Mup\host\share\..\..",
            r"b\..\..\c", r"D:\b\..\c", r"D:\b.", r"D:\b ", r"D:\b:c", "D:b", "",
        ] {
            assert_eq!(target_of(raw, r"C:\a", Style::Win32), None, "{raw}");
        }
        assert_eq!(target_of("../b", "/a", Style::Posix).as_deref(), Some("/b"));
        for raw in ["//host/b", "b/../c", "/dev/zero", "/proc/1"] {
            assert_eq!(target_of(raw, "/a", Style::Posix), None, "{raw}");
        }
    }

    #[test]
    fn a_link_anywhere_on_the_way_is_walked() {
        let links = [(r"C:\near", r"D:\x"), (r"D:\x\far", r"\\host\share"), (r"C:\chain", "near"), (r"C:\up", r"..\x")];
        let ok = |path: &str, last| walked(&links, path, last, Style::Win32).is_ok();
        for path in [r"C:\", r"C:\near", r"C:\near\a\b", r"C:\up\a", r"C:\chain\a", r"C:\none\far", r"D:\x\none\far"] {
            assert!(ok(path, true), "{path}");
        }
        for path in [r"D:\x\far", r"C:\near\far", r"C:\near\far\a", r"C:\chain\far\a", r"C:\locked", r"C:\locked\a"] {
            assert!(!ok(path, true), "{path}");
        }
        // A mapped drive is one by its letter, whatever share it stands for.
        let mapped = [(r"C:\in", r"X:\repo"), (r"X:\repo\out", r"\\host\share")];
        assert_eq!(walked(&mapped, r"C:\in\a", true, Style::Win32).ok().as_deref(), Some(r"X:\repo\a"));
        assert!(walked(&mapped, r"C:\in\out\a", true, Style::Win32).is_err());
        assert!(ok(r"D:\x\far", false) &&!ok(r"D:\x\far\a", false), "the link itself is on this drive");
        // Only the root is no part of the walk.
        let colon = [("/x:", "//host/b"), ("/a/x:", "//host/b")];
        for path in ["/x:", "/x:/c", "/a/x:/c"] {
            assert!(walked(&colon, path, true, Style::Posix).is_err(), "{path}");
        }
    }

    #[test]
    fn links_without_end_are_refused() {
        let circle = [("/a", "b"), ("/b", "a")];
        assert!(walked(&circle, "/a/x", true, Style::Posix).is_err());
        let chain: Vec<(String, String)> = (0..=MOST_LINKS).map(|at| (format!("/l{at}"), format!("l{}", at + 1))).collect();
        let chain: Vec<(&str, &str)> = chain.iter().map(|(link, target)| (link.as_str(), target.as_str())).collect();
        assert!(walked(&chain, "/l1", true, Style::Posix).is_ok() && walked(&chain, "/l0", true, Style::Posix).is_err());
    }

    /// The disk tells a junction as a link too, which every user of Windows may make.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_found_as_a_link() {
        let folder = std::env::temp_dir().join(format!("kit-links-{}", std::process::id()));
        fs::create_dir_all(folder.join("real")).expect("a temp folder");
        let at = |name: &str| folder.join(name).to_str().expect("a text").to_string();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &at("j"), &at("real")]).output().expect("cmd");
        let found = look(&at("j"));
        let (near, below) = (check(&at("j"), true), check(&at(r"j\below"), true));
        let _ = fs::remove_dir(at("j"));
        let _ = fs::remove_dir_all(&folder);
        assert!(made.status.success() && matches!(found, Ok(Found::Link(target)) if target.ends_with("real")));
        assert!(near.is_ok() && below.is_ok());
    }
}
