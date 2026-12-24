//! Is a path on a local drive, judged by its text alone and so before any file call: opening a network or device path
//! can reach another machine.

use crate::jspath::Style;

/// Win32: only `X:\...` or `X:/...`, so every share, device and object-manager spelling is refused. Posix: an absolute
/// path that does not start with `//`.
pub fn is_local(path: &str, style: Style) -> bool {
    match style {
        Style::Win32 => matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic()),
        _ => path.starts_with('/') && !path.starts_with("//"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drive_path_is_local_on_windows() {
        for local in [r"C:\a\b.jsonl", "d:/a", r"C:\Users\SOMEON~1\AppData\a.output"] {
            assert!(is_local(local, Style::Win32), "{local}");
        }
        for other in [r"\\host\share\a", "//host/share/a", r"\/host\share", r"/\host/share", r"\??\UNC\host\share\a.jsonl", r"\\?\C:\a", r"\\.\pipe\a", r"\a", "/a", "C:a", "a", ""] {
            assert!(!is_local(other, Style::Win32), "{other}");
        }
    }

    #[test]
    fn an_absolute_path_is_local_on_posix() {
        assert!(is_local("/home/a", Style::Posix));
        for other in ["//host/a", "a/b", r"C:\a", ""] {
            assert!(!is_local(other, Style::Posix), "{other}");
        }
    }
}
