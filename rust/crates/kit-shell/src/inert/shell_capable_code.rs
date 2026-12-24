//! Whether `node` or `python` code can reach a shell or load code by a computed name. Such code is judged as shell
//! text. The test is a denylist and only ever adds a judgement.

use std::sync::LazyLock;

use fancy_regex::{Regex, RegexBuilder};

use crate::js::SPACE_CLASS;

/// Matched against the code with its ASCII letters lowered, which is JavaScript's `i` flag for an ASCII pattern.
/// `{S}` is `\s`; `{B}` and `{E}` are the start and end of an ASCII word.
const PATTERN: &str = concat!(
    r"child_process",
    r"|{B}(?:exec|execsync|execfile|execfilesync|spawn|spawnsync|fork|system|popen|eval|function)[{S}]*\(",
    r#"|{B}require{E}(?![{S}]*\([{S}]*(['"])[^'"`\\$]*\1[{S}]*\))"#,
    r#"|{B}import[{S}]*\((?![{S}]*(['"])[^'"`\\$]*\2[{S}]*\))"#,
    r"|subprocess|__import__|importlib|getattr[{S}]*\(|{B}pty{E}|ctypes|multiprocessing|posix_spawn|asyncio\.create_subprocess",
    r"|{B}os\.(?:(?:system|popen|startfile|exec{W}*|spawn{W}*|posix_spawn{W}*)|__dict__)",
    r"|{B}from[{S}]+os[{S}]+import{E}[^\n;]*{B}(?:system|popen|startfile|exec{W}*|spawn{W}*|posix_spawn{W}*)",
    r"|{B}vars[{S}]*\([{S}]*os{E}|{B}sys\.modules{E}",
    r"|{B}shell[{S}]*[:=][{S}]*true",
    r"|\$`",
);

const BACKTRACK_LIMIT: usize = 100_000_000;

static SHELL_CAPABLE: LazyLock<Regex> = LazyLock::new(|| {
    let source = PATTERN
        .replace("{S}", SPACE_CLASS)
        .replace("{B}", "(?<![a-z0-9_])")
        .replace("{E}", "(?![a-z0-9_])")
        .replace("{W}", "[a-z0-9_]");
    RegexBuilder::new(&source)
        .backtrack_limit(BACKTRACK_LIMIT)
        .build()
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// True when the code is shell capable, and when the match gives up, which keeps the judgement.
pub fn is_shell_capable(code: &str) -> bool {
    SHELL_CAPABLE.is_match(&code.to_ascii_lowercase()).unwrap_or(true)
}
