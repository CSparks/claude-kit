//! `path.relative(base, path)` as far as the judges need it: whether a normalised absolute path is `base` or below it.

use kit_base::jspath::Style;

/// What follows `base` in `path`: empty when they are the same place, `None` when `path` is neither. Windows compares
/// without case.
pub(super) fn rest_under(base: &str, path: &str) -> Option<String> {
    let style = Style::native();
    let fold = |p: &str| if style == Style::Win32 { p.to_lowercase() } else { p.to_string() };
    let (base, path) = (fold(base), fold(path));
    let base = base.trim_end_matches(style.sep());
    let rest = path.trim_end_matches(style.sep()).strip_prefix(base)?;
    if rest.is_empty() {
        return Some(String::new());
    }
    rest.strip_prefix(style.sep()).map(str::to_string)
}
