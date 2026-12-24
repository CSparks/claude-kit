//! Do two path lists touch the same file or directory (hooks/lib/path-overlap.mjs).

const ANY: &str = "*";

fn norm(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

fn touches(a: &str, b: &str) -> bool {
    a == ANY || b == ANY || a == b || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/')) || b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))
}

/// True when any path of `a` equals, contains or lies inside any path of `b`; `*` touches everything.
pub fn overlaps<A: AsRef<str>, B: AsRef<str>>(a: &[A], b: &[B]) -> bool {
    let right: Vec<String> = b.iter().map(|p| norm(p.as_ref())).collect();
    a.iter().map(|p| norm(p.as_ref())).any(|x| right.iter().any(|y| touches(&x, y)))
}

/// `overlaps` with `*` (unknown paths) set aside.
pub fn same_files<A: AsRef<str>, B: AsRef<str>>(a: &[A], b: &[B]) -> bool {
    let known_a: Vec<&str> = a.iter().map(AsRef::as_ref).filter(|p| *p != ANY).collect();
    let known_b: Vec<&str> = b.iter().map(AsRef::as_ref).filter(|p| *p != ANY).collect();
    overlaps(&known_a, &known_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_touches_itself_its_parents_and_star() {
        assert!(overlaps(&["a\\b/"], &["a/b"]));
        assert!(overlaps(&["a/b/c"], &["a/b"]));
        assert!(overlaps(&["a"], &["a/b"]));
        assert!(!overlaps(&["ab"], &["a"]));
        assert!(overlaps(&["*"], &["x"]));
        assert!(!same_files(&["*"], &["x"]));
        assert!(same_files(&["*", "x"], &["x/y"]));
        assert!(!overlaps::<&str, &str>(&[], &["x"]));
    }
}
