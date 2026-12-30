//! Which words may be an address of a file. Only what is plainly another machine's address passes: a sign that a program
//! may expand is refused where it stands before a colon, unread.

/// What an address of another machine starts with.
pub const REMOTE: &[&str] = &["http://", "https://", "ssh://", "git://"];
const FILE_ADDRESS: &str = "file:";
/// Programs that open addresses, by their name without folder and extension.
const FETCHERS: &[&str] = &["curl", "wget", "wget2", "aria2c", "invoke-webrequest", "iwr", "invoke-restmethod", "irm", "start-bitstransfer"];
/// Names inside a word that do the same.
const FETCHING_TYPES: &[&str] = &["webclient", "httpclient", "webrequest"];

/// Whether the word `word`, whose program name is `tool`, opens addresses.
pub fn fetches(word: &str, tool: &str) -> bool {
    let word = word.to_ascii_lowercase();
    FETCHERS.contains(&tool) || FETCHING_TYPES.iter().any(|name| word.contains(name))
}

/// Whether `word` begins with `lead`, in any case.
fn begins(word: &str, lead: &str) -> bool {
    word.get(..lead.len()).is_some_and(|start| start.eq_ignore_ascii_case(lead))
}

pub fn is_remote(word: &str) -> bool {
    REMOTE.iter().any(|scheme| begins(word, scheme))
}

fn is_drive(scheme: &str) -> bool {
    scheme.len() == 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Whether what stands behind a colon leads somewhere by a slash or hides letters behind `%`.
fn leads_or_hides(rest: &str) -> bool {
    rest.starts_with(['/', '\\']) || rest.contains('%')
}

/// Whether `scheme` holds a sign that a shell or a program expands. The braces of `${HOME}` and `HEAD@{1}` and the `^` of
/// `HEAD^` are none.
fn is_patterned(scheme: &str) -> bool {
    let (mut before, mut in_name) = (' ', false);
    scheme.trim_end_matches('^').chars().any(|sign| {
        let opens_name = sign == '{' && matches!(before, '$' | '@');
        let closes_name = sign == '}' && in_name;
        in_name = opens_name || (in_name && !closes_name);
        before = sign;
        matches!(sign, '{' | '}' | '[' | ']' | '\\' | '`' | '^') && !opens_name && !closes_name
    })
}

/// Whether `file:` stands in the word where an address can begin. `is_strict`: with nothing behind it as well.
fn holds_file_address(word: &str, is_strict: bool) -> bool {
    let lower = word.to_ascii_lowercase();
    lower.match_indices(FILE_ADDRESS).any(|(at, _)| {
        let (before, rest) = (&lower[..at], &lower[at + FILE_ADDRESS.len()..]);
        if before.is_empty() { is_strict || leads_or_hides(rest) } else { !before.ends_with(char::is_alphabetic) && !rest.is_empty() }
    })
}

/// Whether `word` may be an address of a file. `is_strict`: the project lists closed files or the line fetches, so a bare
/// `file:` is refused too. `is_fetched`: a word of a line that fetches, where every address begins with its remote scheme and
/// no other word holds a pattern.
pub fn may_be_a_file(word: &str, is_strict: bool, is_fetched: bool) -> bool {
    if is_remote(word) {
        return false;
    }
    if holds_file_address(word, is_strict) || (is_fetched && word.contains(['{', '['])) {
        return true;
    }
    let Some((scheme, rest)) = word.split_once(':') else { return false };
    if is_drive(scheme) {
        return rest.contains("://") || (rest.starts_with("//") && (rest[2..].starts_with('/') || rest.contains([':', '%'])));
    }
    let leads = leads_or_hides(rest);
    word.contains("://") || (is_fetched && leads) || (is_patterned(scheme) && (rest.contains(['/', '%']) || (is_fetched && !rest.is_empty())))
}
