//! The words of a hyphenated file name are no write verbs. For a line whose pipes feed only readers: where code is fed
//! to an interpreter or a shell, a file name may be the only sign of what it writes, and the text is judged as written.

use std::borrow::Cow;
use std::sync::LazyLock;

use fancy_regex::Regex;

use super::{ascii_any_case, fancy};
use crate::source_path::SOURCE_EXT;

// Two or more name parts joined by hyphens, then a file extension. A lone verb (`cp.sh`) and a verb with no extension
// (`remove-item`) are left as written.
static HYPHENATED_FILE: LazyLock<Regex> = LazyLock::new(|| {
    let extensions = ascii_any_case(&format!("{SOURCE_EXT}|md|txt|json"));
    fancy(&format!(
        r"(?<![A-Za-z0-9_.-])[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)+(?=\.(?:{extensions})(?![A-Za-z0-9_.-]))"
    ))
});

/// `text` with each hyphenated file name's stem blanked, every other character in place.
pub fn mask_file_names(text: &str) -> Cow<'_, str> {
    let mut out = String::new();
    let mut done = 0;
    for found in HYPHENATED_FILE.find_iter(text).map_while(Result::ok) {
        out.push_str(&text[done..found.start()]);
        out.extend(std::iter::repeat_n('_', found.end() - found.start()));
        done = found.end();
    }
    if done == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[done..]);
    Cow::Owned(out)
}
