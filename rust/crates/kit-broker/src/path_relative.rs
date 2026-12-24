//! Node's `path.relative` for two resolved paths. `kit_base::jspath` has no twin of it; it belongs there.

use kit_base::jspath::Style;

fn parts(style: Style, path: &str) -> Vec<&str> {
    path.split(|c| c == '/' || (style == Style::Win32 && c == '\\')).filter(|p| !p.is_empty()).collect()
}

/// The way from `from` to `to`, both absolute and normalised. Windows compares names without case, and a target on
/// another drive is returned whole.
pub fn relative(style: Style, from: &str, to: &str) -> String {
    let same = |a: &str, b: &str| match style {
        Style::Win32 => a.to_lowercase() == b.to_lowercase(),
        Style::Posix => a == b,
    };
    let (a, b) = (parts(style, from), parts(style, to));
    let common = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    if style == Style::Win32 && common == 0 {
        return to.to_string();
    }
    let ups = std::iter::repeat_n("..", a.len() - common);
    ups.chain(b[common..].iter().copied()).collect::<Vec<_>>().join(&style.sep().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_matches_node() {
        for (from, to, want) in [
            ("C:\\a\\b", "C:\\a\\b", ""),
            ("C:\\a\\b", "c:\\A\\b\\c\\d", "c\\d"),
            ("C:\\a\\b", "C:\\a\\x", "..\\x"),
            ("C:\\a", "D:\\b", "D:\\b"),
        ] {
            assert_eq!(relative(Style::Win32, from, to), want, "{from} {to}");
        }
        assert_eq!(relative(Style::Posix, "/a/b", "/c"), "../../c");
        assert_eq!(relative(Style::Posix, "/", "/c/d"), "c/d");
    }
}
