//! Where the links on the way to a local path lead, asked link by link: following one that names a share would reach the
//! other machine.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::judged;
use crate::jspath::{self, Style};

/// How many links one path may go through, as many as Linux follows.
const MOST_LINKS: usize = 40;
/// How long a folder counts as walked: the paths one check opens share most of their folders.
const REMEMBERED: Duration = Duration::from_secs(1);
/// The spellings Windows gives a link's target in.
const TARGET_PREFIXES: [&str; 2] = [r"\\?\", r"\??\"];

/// Folders found to be no link, and when.
static WALKED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

fn is_walked(folder: &str) -> bool {
    WALKED.lock().unwrap_or_else(PoisonError::into_inner).get(folder).is_some_and(|at| at.elapsed() < REMEMBERED)
}

fn remember(folder: &str) {
    let mut walked = WALKED.lock().unwrap_or_else(PoisonError::into_inner);
    walked.retain(|_, at| at.elapsed() < REMEMBERED);
    walked.insert(folder.to_string(), Instant::now());
}

/// The full path a link in `folder` with the target `raw` leads to; None for one off the local drives.
fn target_of(raw: &str, folder: &str, style: Style) -> Option<String> {
    let drive = TARGET_PREFIXES.iter().find_map(|prefix| raw.strip_prefix(prefix)).filter(|rest| super::is_local(rest, style));
    judged(drive.unwrap_or(raw), folder, style)
}

/// An error when a link on the way to `path` leads off the local drives. Without `last` a link that `path` is itself is
/// left alone. What is not there ends the walk: nothing is followed from it.
pub fn check(path: &str, last: bool) -> io::Result<()> {
    let style = Style::native();
    let mut path = path.to_string();
    for _ in 0..MOST_LINKS {
        let Some(next) = past_first_link(&path, last, style)? else { return Ok(()) };
        path = next;
    }
    Err(io::Error::other(format!("{path}: too many links")))
}

/// `path` with its first link replaced by what the link names; None when it goes through none.
fn past_first_link(path: &str, last: bool, style: Style) -> io::Result<Option<String>> {
    let is_sep = |c: char| c == style.sep() || c == '/';
    let ends = path.char_indices().filter(|(_, c)| is_sep(*c)).map(|(at, _)| at).chain([path.len()]);
    for end in ends {
        let part = &path[..end];
        let is_root = part.is_empty() || part.ends_with(':');
        if is_root || part.ends_with(is_sep) || end == path.len() && !last || is_walked(part) {
            continue;
        }
        let found = match fs::symlink_metadata(part) {
            Ok(found) => found,
            Err(why) if matches!(why.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(None),
            Err(why) => return Err(why),
        };
        if found.file_type().is_symlink() {
            let folder = jspath::dirname(style, part);
            let Some(target) = fs::read_link(part).ok().and_then(|raw| target_of(raw.to_str()?, &folder, style)) else {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{part} is a link that leads off the local drives")));
            };
            return Ok(Some(format!("{target}{}", &path[end..])));
        }
        if found.is_dir() {
            remember(part);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(String);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("kit-links-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("real/below")).expect("a temp folder");
            fs::write(dir.join("real/below/a.txt"), "a").expect("a file");
            Folder(dir.to_str().expect("a text").to_string())
        }

        fn at(&self, below: &str) -> String {
            jspath::join(Style::native(), &[&self.0, below])
        }

        /// False where this user may make no link.
        fn link(&self, name: &str, target: &str) -> bool {
            #[cfg(windows)]
            return std::os::windows::fs::symlink_dir(target, self.at(name)).is_ok();
            #[cfg(unix)]
            return std::os::unix::fs::symlink(target, self.at(name)).is_ok();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_target_is_read_in_every_spelling_windows_gives_it() {
        for (raw, full) in [(r"\??\D:\b", r"D:\b"), (r"\\?\D:\b", r"D:\b"), (r"..\b", r"C:\b"), (r"D:\b", r"D:\b")] {
            assert_eq!(target_of(raw, r"C:\a", Style::Win32).as_deref(), Some(full), "{raw}");
        }
        for raw in [r"\\host\share", r"\??\UNC\host\share", r"\\?\UNC\host\share", r"\Device\Mup\host\share\..\..\..\..\nul", r"\??\Volume{1}\b", r"\??\D:\con"] {
            assert_eq!(target_of(raw, r"C:\a", Style::Win32), None, "{raw}");
        }
    }

    #[test]
    fn a_link_to_a_local_folder_is_followed_and_one_to_a_share_is_not() {
        let temp = Folder::new("share");
        assert!(check(&temp.at("real/below/a.txt"), true).is_ok() && check(&temp.at("none/a.txt"), true).is_ok());
        if !temp.link("near", &temp.at("real")) {
            println!("this user may make no link");
            return;
        }
        assert!(check(&temp.at("near/below/a.txt"), true).is_ok());
        assert!(temp.link("up", "real") && check(&temp.at("up/below/a.txt"), true).is_ok());
        for (name, target) in [("far", "//kit-no-such-host.invalid/share"), ("chain", "far")] {
            assert!(temp.link(name, target));
            for below in ["", "/a.txt", "/below/../a.txt"] {
                let refused = check(&temp.at(&format!("{name}{below}")), true).expect_err("it leads to a share");
                assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{name}{below}");
            }
            assert!(check(&temp.at(name), false).is_ok(), "the link itself is on this drive");
        }
    }

    #[test]
    fn links_that_go_in_a_circle_end() {
        let temp = Folder::new("circle");
        if temp.link("a", "b") && temp.link("b", "a") {
            assert!(check(&temp.at("a/x"), true).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_is_a_link_too() {
        let temp = Folder::new("junction");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &temp.at("j").replace('/', "\\"), &temp.at("real").replace('/', "\\")]).output().expect("cmd");
        assert!(made.status.success());
        assert!(check(&temp.at("j/below/a.txt"), true).is_ok());
        assert!(past_first_link(&temp.at("j/below"), true, Style::Win32).expect("walked").is_some_and(|next| next.ends_with(r"real\below")));
    }
}
