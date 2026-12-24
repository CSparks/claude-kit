//! Source-file size limits shared by the pre-write gate and the structure audit (hooks/lib/limits.mjs).

pub const FILE_SOFT: i64 = 300;
pub const FILE_HARD: i64 = 600;
/// Net lines an already-oversized file may still gain.
pub const OVERSIZED_NET_GROWTH_ALLOWED: i64 = 3;

/// `'block' | 'warn' | 'ok'` for a file going from `before` lines (0 when new) to `after` lines.
pub fn file_length_verdict(before: i64, after: i64) -> &'static str {
    if after > FILE_HARD {
        let was_oversized = before > FILE_HARD;
        return if was_oversized && after - before <= OVERSIZED_NET_GROWTH_ALLOWED { "warn" } else { "block" };
    }
    if after > FILE_SOFT {
        "warn"
    } else {
        "ok"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_follow_the_two_limits_and_the_shrink_allowance() {
        assert_eq!(file_length_verdict(0, 300), "ok");
        assert_eq!(file_length_verdict(0, 301), "warn");
        assert_eq!(file_length_verdict(0, 601), "block");
        assert_eq!(file_length_verdict(700, 703), "warn");
        assert_eq!(file_length_verdict(700, 704), "block");
        assert_eq!(file_length_verdict(600, 601), "block");
    }
}
