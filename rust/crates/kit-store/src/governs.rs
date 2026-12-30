//! Whether a path an item names covers a file (scripts/q-governing.mjs).

/// Forward slashes, no `./` before and no slash after.
pub fn norm(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.strip_prefix("./").unwrap_or(&path).trim_end_matches('/').to_string()
}

/// `text` against a pattern whose `*` stands for anything, letter case apart.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = pattern.split('*').collect();
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else { return false };
    let Some(rest) = text.strip_prefix(first) else { return false };
    if parts.len() == 1 {
        return rest.is_empty();
    }
    let Some(mut middle) = rest.strip_suffix(last) else { return false };
    parts[1..parts.len() - 1].iter().all(|part| match middle.find(part) {
        Some(at) => {
            middle = &middle[at + part.len()..];
            true
        }
        None => false,
    })
}

/// True when the pattern names the file, a folder around it, a folder in it, or matches it.
pub fn covers(pattern: &str, file: &str) -> bool {
    let (pattern, file) = (norm(pattern), norm(file));
    if pattern.is_empty() || file.is_empty() {
        return false;
    }
    let inside = |inner: &str, outer: &str| inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'));
    if let Some(star) = pattern.find('*') {
        let top = file.split('/').next().unwrap_or("");
        let literal = norm(&pattern[..star]);
        return matches(&pattern, &file)
            || matches(&pattern, &format!("{top}/x"))
            || (!literal.is_empty() && (literal == file || inside(&literal, &file)));
    }
    pattern == file || inside(&file, &pattern) || inside(&pattern, &file)
}
