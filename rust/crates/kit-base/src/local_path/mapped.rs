//! Files of a drive letter the user mapped to a share. The letter is his own choice, so the drive counts as local and its
//! files keep the letter, though the system calls them by the share.

use super::{is_local, links, DRIVE_LENGTH};
use crate::jspath::Style;

/// `real`, what the system calls the file at the full path `path`, spelled with the letter of the drive it was reached by:
/// the one its links lead to, or its own. None when neither drive is that share. `true_name` asks the system for a name.
pub(crate) fn by_drive_letter(path: &str, real: &str, true_name: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let followed = links::followed(path, true).ok()?;
    [followed.as_str(), path].iter().find_map(|path| spelled(path, real, true_name))
}

fn spelled(path: &str, real: &str, true_name: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let drive = is_local(path, Style::Win32).then(|| path[..DRIVE_LENGTH].to_uppercase())?;
    let share = true_name(&format!("{drive}\\"))?;
    let share = share.trim_end_matches('\\');
    let (start, below) = real.split_at_checked(share.len())?;
    let is_on_it = start.eq_ignore_ascii_case(share) && (below.is_empty() || below.starts_with('\\'));
    is_on_it.then(|| format!("{drive}\\{}", below.trim_start_matches('\\')))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine whose `X:` is a share and whose `Y:` is a folder of another.
    fn system(path: &str) -> Option<String> {
        let share = [("X:\\", r"\\?\UNC\host\share"), ("Y:\\", r"\\?\UNC\host\other\deep\"), ("C:\\", r"\\?\C:\")];
        share.iter().find(|(root, _)| *root == path).map(|(_, name)| name.to_string())
    }

    #[test]
    fn a_file_of_a_mapped_drive_keeps_the_letter() {
        for (path, real, spelling) in [
            (r"x:\Repo\a.rs", r"\\?\UNC\Host\Share\repo\a.rs", r"X:\repo\a.rs"),
            ("X:/", r"\\?\UNC\host\share\", r"X:\"),
            (r"X:\", r"\\?\UNC\host\share", r"X:\"),
            (r"Y:\a", r"\\?\UNC\host\other\deep\a", r"Y:\a"),
        ] {
            let told = spelled(path, real, &system);
            assert_eq!(told.as_deref(), Some(spelling), "{path}");
            assert!(is_local(&told.unwrap(), Style::Win32));
        }
    }

    #[test]
    fn a_file_of_another_share_has_no_letter() {
        for (path, real) in [
            (r"X:\a", r"\\?\UNC\host\share2\a"),
            (r"Y:\a", r"\\?\UNC\host\other\a"),
            (r"C:\link", r"\\?\UNC\host\share\a"),
            (r"Q:\a", r"\\?\UNC\host\share\a"),
            (r"\\host\share\a", r"\\?\UNC\host\share\a"),
        ] {
            assert_eq!(spelled(path, real, &system), None, "{path}");
        }
    }

    /// The path of the program itself stands for one no link leads away from.
    #[cfg(windows)]
    #[test]
    fn a_path_is_walked_and_then_named_by_its_drive() {
        let here = env!("CARGO_MANIFEST_DIR");
        let drive = here[..DRIVE_LENGTH].to_uppercase();
        let mapped = |path: &str| (path == format!("{drive}\\")).then(|| r"\\?\UNC\host\share".to_string());
        assert_eq!(by_drive_letter(here, r"\\?\UNC\host\share\kit", &mapped), Some(format!("{drive}\\kit")));
        assert_eq!(by_drive_letter(r"\\host\share\kit", r"\\?\UNC\host\share\kit", &mapped), None);
    }
}
