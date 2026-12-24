//! The longest run of consecutive words two texts share (hooks/lib/shared-run.mjs).

use crate::js::re;

fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    re!("[a-z0-9]+").find_iter(&lower).map(|m| m.as_str().to_string()).collect()
}

/// Words in the longest common run, case-insensitive, letters and digits.
pub fn longest_shared_run(a: &str, b: &str) -> usize {
    let (x, y) = (words(a), words(b));
    let mut best = 0;
    let mut prev = vec![0usize; y.len() + 1];
    for word in &x {
        let mut row = vec![0usize; y.len() + 1];
        for (j, other) in y.iter().enumerate() {
            if word == other {
                row[j + 1] = prev[j] + 1;
                best = best.max(row[j + 1]);
            }
        }
        prev = row;
    }
    best
}
