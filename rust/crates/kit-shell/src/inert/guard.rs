//! `path.relative` for two absolute paths (scripts/move-lines/guard.mjs).

use kit_base::jspath::{resolve, Style};

/// `path.relative` for two absolute paths; Windows compares without case.
pub fn relative(from: &str, to: &str) -> String {
    let style = Style::native();
    let (from, to) = (resolve(style, from, &[]), resolve(style, to, &[]));
    let parts = |p: &str| p.split(style.sep()).filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let same = |a: &String, b: &String| {
        if style == Style::Win32 { a.to_lowercase() == b.to_lowercase() } else { a == b }
    };
    let (a, b) = (parts(&from), parts(&to));
    let common = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    if common == 0 && style == Style::Win32 {
        return to;
    }
    let mut out = vec!["..".to_string(); a.len() - common];
    out.extend_from_slice(&b[common..]);
    out.join(&style.sep().to_string())
}
