//! Which capture signal makes a message a request (hooks/lib/request-signal.mjs): one that matches only a time phrase
//! counts where the sentence also asks.

use std::sync::LazyLock;

use fancy_regex::Regex;
use kit_base::jstext;

pub const DEFAULT_SIGNALS: &[&str] = &[
    "i'?d like", "can you (add|make|build|create|write|set ?up)", "could you (add|make|build|create)",
    "we should", "you should (add|make|build)", "in the future", "eventually", "down the (road|line)",
    "don'?t forget", "it would be (nice|good|great)", r"let'?s\b.*\blater\b", "remember to",
    "at some point", "would be (nice|good|worth)",
    r"there (needs?|should|has|have|is|are|'?s)\b", "needs? to (be|have|feel|look|work|render|exist)",
    "should(n'?t)? (be|have|feel|look|render|work|exist)", "do(es)? ?(n'?t| not) (feel|look|work|render|line up|match|exist)",
    "is ?n'?t (working|right|correct|enough)", r"too (slow|fast|narrow|wide|small|big|dark|bright|short|tall|low|high|thin|sparse)\b",
    r"\b(is|are) (too|way too|not)\b", r"\b(is|are|seems?|looks?) broken\b", r"no (easy )?way to\b",
    r"needs? (a )?(fix|fixing|wider|widening|work)\b", r"fix (this|the|that|it|these|those)\b",
    "make (it|them|the|this|these) ", "add (a|an|the|some|more) ", r"feels? (like|too|wrong|off)\b",
    "should feel", r"near .{0,16} enough\b", r"not .{0,16} enough\b",
];

static TIME_ONLY: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"(?i)^(?:at some point|eventually|in the future|down the (?:road|line))$").ok());

static ASK_CUE: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    let modal = "(?:should|could|can|need(?:s)?|must|have to|ought|want|may|might|would)";
    regex::Regex::new(&format!(
        r"(?i)(?-u:\b)(?:let'?s|i'?d|i want|i need|please|gotta)(?-u:\b)|(?-u:\b)(?:we|you)\s+{modal}(?-u:\b)|(?-u:\b){modal}\s+(?:we|you)(?-u:\b)|(?-u:\b)(?:needs?|should|has to|have to)(?-u:\b)"
    ))
    .ok()
});

/// Split after `.`, `!` or `?` followed by space, and at line ends.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let mut start = 0;
        let mut ended = false;
        for (at, c) in line.char_indices() {
            if ended && jstext::is_space(c) {
                out.push(&line[start..at]);
                start = at;
            }
            ended = matches!(c, '.' | '!' | '?');
        }
        out.push(&line[start..]);
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn counts(re: &Regex, text: &str) -> bool {
    let Ok(Some(found)) = re.find(text) else { return false };
    if !TIME_ONLY.as_ref().is_some_and(|t| t.is_match(jstext::trim(found.as_str()))) {
        return true;
    }
    sentences(text).iter().any(|s| re.is_match(s).unwrap_or(false) && ASK_CUE.as_ref().is_some_and(|cue| cue.is_match(s)))
}

pub fn is_request(signals: &[Regex], text: &str) -> bool {
    signals.iter().any(|re| counts(re, text))
}
