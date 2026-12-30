//! Node's `path` functions. `std::path` neither normalises nor switches separators, so the hooks' path texts would
//! differ. `Style` picks `path.win32` or `path.posix`; `realpath` is `fs.realpathSync.native`.

use crate::local_path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Win32,
    Posix,
}

impl Style {
    pub fn native() -> Style {
        if cfg!(windows) { Style::Win32 } else { Style::Posix }
    }

    pub fn sep(self) -> char {
        match self {
            Style::Win32 => '\\',
            Style::Posix => '/',
        }
    }

    fn is_sep(self, c: char) -> bool {
        c == '/' || (self == Style::Win32 && c == '\\')
    }
}

fn has_drive(style: Style, path: &str) -> bool {
    let b = path.as_bytes();
    style == Style::Win32 && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// The byte length of the root (`C:\`, `C:`, `\\server\share\`, `/`), 0 for a relative path.
pub(crate) fn root_len(style: Style, path: &str) -> usize {
    let sep_at = |i: usize| path[i..].chars().next().is_some_and(|c| style.is_sep(c));
    if has_drive(style, path) {
        return if path.len() > 2 && sep_at(2) { 3 } else { 2 };
    }
    if path.is_empty() || !sep_at(0) {
        return 0;
    }
    if style == Style::Win32 && path.len() > 2 && sep_at(1) && !sep_at(2) {
        let mut parts = 0;
        let mut in_part = false;
        for (i, c) in path.char_indices().skip(2) {
            if style.is_sep(c) {
                if parts == 2 {
                    return i + 1;
                }
                in_part = false;
            } else if !in_part {
                in_part = true;
                parts += 1;
            }
        }
        if parts == 2 {
            return path.len();
        }
    }
    1
}

pub fn is_absolute(style: Style, path: &str) -> bool {
    let root = root_len(style, path);
    root > 0 && !(has_drive(style, path) && root == 2)
}

pub fn normalize(style: Style, path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let sep = style.sep();
    let root = root_len(style, path);
    let absolute = is_absolute(style, path);
    let mut head: String = path[..root].chars().map(|c| if style.is_sep(c) { sep } else { c }).collect();
    let unc = style == Style::Win32 && head.starts_with("\\\\");
    if unc && !head.ends_with(sep) {
        head.push(sep);
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path[root..].split(|c| style.is_sep(c)) {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let mut tail = parts.join(&sep.to_string());
    if tail.is_empty() && !absolute {
        tail.push('.');
    }
    if !tail.is_empty() && path.ends_with(|c| style.is_sep(c)) {
        tail.push(sep);
    }
    head + &tail
}

pub fn join(style: Style, parts: &[&str]) -> String {
    let joined = parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(&style.sep().to_string());
    if joined.is_empty() {
        return ".".to_string();
    }
    normalize(style, &joined)
}

/// `path.resolve(cwd, ...parts)`: absolute, normalised, with no trailing separator. `cwd` must be absolute.
pub fn resolve(style: Style, cwd: &str, parts: &[&str]) -> String {
    let mut full = cwd.to_string();
    for part in parts.iter().filter(|p| !p.is_empty()) {
        let rooted = root_len(style, part) > 0;
        if is_absolute(style, part) {
            let same_drive = style == Style::Win32 && root_len(style, part) == 1 && has_drive(style, &full);
            full = if same_drive { format!("{}{part}", &full[..2]) } else { part.to_string() };
        } else if rooted && !(has_drive(style, &full) && full[..1].eq_ignore_ascii_case(&part[..1])) {
            full = format!("{}{}{}", &part[..2], style.sep(), &part[2..]);
        } else {
            let rest = if rooted { &part[2..] } else { part };
            full = format!("{full}{}{rest}", style.sep());
        }
    }
    let mut out = normalize(style, &full);
    let root = root_len(style, &out);
    while out.len() > root && out.ends_with(style.sep()) {
        out.pop();
    }
    out
}

pub fn dirname(style: Style, path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let root = root_len(style, path);
    let rest = path[root..].trim_end_matches(|c| style.is_sep(c));
    match rest.rfind(|c| style.is_sep(c)) {
        Some(at) => path[..root + at].to_string(),
        None if root > 0 => path[..root].to_string(),
        None => ".".to_string(),
    }
}

pub fn basename(style: Style, path: &str) -> &str {
    let start = if has_drive(style, path) { 2 } else { 0 };
    let rest = path[start..].trim_end_matches(|c| style.is_sep(c));
    match rest.rfind(|c| style.is_sep(c)) {
        Some(at) => &rest[at + 1..],
        None => rest,
    }
}

/// `path.relative` for two absolute, normalised paths. Windows compares names without case, and a target on another
/// drive is returned whole.
pub fn relative(style: Style, from: &str, to: &str) -> String {
    let parts = |path: &str| -> Vec<String> { path.split(|c| style.is_sep(c)).filter(|p| !p.is_empty()).map(str::to_string).collect() };
    let same = |(a, b): &(&String, &String)| match style {
        Style::Win32 => a.to_lowercase() == b.to_lowercase(),
        Style::Posix => a == b,
    };
    let (a, b) = (parts(from), parts(to));
    let common = a.iter().zip(&b).take_while(same).count();
    if style == Style::Win32 && common == 0 {
        return to.to_string();
    }
    let ups = std::iter::repeat_n("..", a.len() - common);
    ups.chain(b[common..].iter().map(String::as_str)).collect::<Vec<_>>().join(&style.sep().to_string())
}

pub fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// The path with links, short names and letter case resolved, without Windows' `\\?\` prefix. `None` when it cannot be, and
/// for a path that leads off the local drives by its text or by a link: the other machine is never asked. A drive letter
/// mapped to a share is a local drive, and its files keep the letter. A name Windows reads otherwise than it is written
/// (`a.`) gives the file it stands for, so a judgement by the real path holds.
pub fn realpath(path: &str) -> Option<String> {
    let full = local_path::asked(path)?;
    let true_name = |path: &str| Some(std::fs::canonicalize(path).ok()?.to_str()?.to_string());
    let real = true_name(&full)?;
    let plain = real.strip_prefix("\\\\?\\").unwrap_or(&real);
    if local_path::is_local(plain, Style::native()) {
        return Some(plain.to_string());
    }
    local_path::mapped::by_drive_letter(&full, &real, &true_name)
}

/// The real path of the nearest folder above `path` that has one, or of the path itself, with the rest of the path after
/// it. `path` is a full one, and is given back where nothing above it can be resolved.
pub fn nearest_real(path: &str) -> String {
    let style = Style::native();
    let mut at = path.to_string();
    let mut below = Vec::new();
    loop {
        if let Some(real) = realpath(&at) {
            let parts: Vec<&str> = std::iter::once(real.as_str()).chain(below.iter().rev().map(String::as_str)).collect();
            return join(style, &parts);
        }
        let above = dirname(style, &at);
        if above == at {
            return path.to_string();
        }
        below.push(basename(style, &at).to_string());
        at = above;
    }
}
