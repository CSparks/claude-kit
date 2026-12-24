//! A Git Bash path as the native path: `/c/x` is `c:/x` everywhere, `/tmp[/x]` is the temp folder on Windows.

/// `windows` and `temp` come from the caller's environment (`Env::is_windows`, `Env::temp_dir`).
pub fn msys_to_native(path: &str, windows: bool, temp: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        return format!("{}:/{}", &path[1..2], &path[3..]);
    }
    match path.strip_prefix("/tmp") {
        Some(rest) if windows && (rest.is_empty() || rest.starts_with('/')) => format!("{}{rest}", temp.replace('\\', "/")),
        _ => path.to_string(),
    }
}
