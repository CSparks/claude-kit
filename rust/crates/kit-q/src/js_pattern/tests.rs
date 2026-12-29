use super::*;
use crate::pattern::Pattern;

const LINE: Options = Options { ignore_case: false, multiline: false };
const WHOLE_FILE: Options = Options { ignore_case: false, multiline: true };

/// `[pattern, text, the matches JavaScript finds]`; none for a pattern it refuses. Asked of Node when the table was written.
const CASES: &[(&str, &str, Option<&[&str]>)] = &[
    (r"fn\s+(\w+)\(", "fn  go(a)", Some(&["fn  go("])),
    ("a{", "a{b", Some(&["a{"])),
    ("a{}", "a{}", Some(&["a{}"])),
    ("a{,2}", "a{,2}", Some(&["a{,2}"])),
    ("a{2}", "aaa", Some(&["aa"])),
    ("a{1,2}?", "aaa", Some(&["a", "a", "a"])),
    ("{2}", "a", None),
    ("a{2,1}", "a", None),
    ("*a", "a", None),
    ("a**", "a", None),
    ("(a", "a", None),
    ("a)", "a", None),
    ("[a", "a", None),
    ("a\\", "a", None),
    ("(?i)a", "a", None),
    ("[b-a]", "a", None),
    ("]", "a]", Some(&["]"])),
    ("}", "a}", Some(&["}"])),
    (r"[[&&]", "[&", Some(&["[", "&"])),
    (r"[a--]", "a-b", None),
    (r"[\w-.]+", "a-b.c d", Some(&["a-b.c", "d"])),
    (r"[^]", "a\n", Some(&["a", "\n"])),
    (r"[]", "a", Some(&[])),
    (r"\bcat\b", "cat concat cat_ écat", Some(&["cat", "cat"])),
    (r"\Bat", "cat at", Some(&["at"])),
    (r"\w+", "né_1", Some(&["n", "_1"])),
    (r"\d", "٣3", Some(&["3"])),
    (r"a\sb", "a\u{a0}b", Some(&["a\u{a0}b"])),
    (r"a.b", "a\rb a-b", Some(&["a-b"])),
    (r"\-\<\/\_", "-</_", Some(&["-</_"])),
    (r"\x41\u0042\103", "ABC", Some(&["ABC"])),
    (r"\x4", "x4", Some(&["x4"])),
    (r"(a)\1", "aa", Some(&["aa"])),
    (r"\1", "\u{1}", Some(&["\u{1}"])),
    (r"(?<q>['x])a\k<q>", "'a' xa'", Some(&["'a'"])),
    (r"\k<q>", "k<q>", Some(&["k<q>"])),
    (r"foo(?!bar)", "foobar foobaz", Some(&["foo"])),
    (r"(?<=let )\w+", "let x var y", Some(&["x"])),
    (r"(?<!let )\b[xy]\b", "let x var y", Some(&["y"])),
    (r"a|", "a", Some(&["a"])),
    (r"[\b]", "\u{8}", Some(&["\u{8}"])),
    (r"\cJ", "\n", Some(&["\n"])),
    (r"x$", "x\r", Some(&[])),
    (r"^x", "ax", Some(&[])),
    (r"#~-&", "#~-&", Some(&["#~-&"])),
    (r"[#~&-]+", "#~-&", Some(&["#~-&"])),
];

fn found<'a>(source: &str, text: &'a str, options: Options) -> Option<Vec<&'a str>> {
    match Pattern::new(source, options) {
        Ok(pattern) => Some(pattern.spans(text).unwrap().into_iter().map(|(start, end)| &text[start..end]).collect()),
        Err(refused) => {
            assert_eq!(refused, Refused::Invalid, "{source}");
            None
        }
    }
}

#[test]
fn a_pattern_finds_what_it_finds_in_javascript() {
    for (source, text, expected) in CASES {
        assert_eq!(found(source, text, LINE).as_deref(), *expected, "{source} in {text:?}");
    }
}

#[test]
fn over_a_whole_file_a_dot_takes_newlines_and_the_edges_are_those_of_a_line() {
    assert_eq!(found("a.b", "a\nb", WHOLE_FILE).unwrap(), ["a\nb"]);
    assert_eq!(found("^b$", "a\r\nb\r\nc", WHOLE_FILE).unwrap(), ["b"]);
    assert_eq!(found(r"^b$(?!\nd)", "b\nc\nb\nd", WHOLE_FILE).unwrap(), ["b"]);
    assert_eq!(found("c$", "a\nc", WHOLE_FILE).unwrap(), ["c"]);
}

#[test]
fn letter_case_is_ignored_on_both_engines() {
    let any_case = Options { ignore_case: true, multiline: false };
    assert_eq!(found("abc", "ABC abc", any_case).unwrap(), ["ABC", "abc"]);
    assert_eq!(found("abc(?!d)", "ABCD aBc", any_case).unwrap(), ["aBc"]);
}

#[test]
fn a_look_behind_of_no_fixed_length_is_told_from_a_pattern_javascript_refuses() {
    assert_eq!(Pattern::new(r"(?<=a+)b", LINE).err(), Some(Refused::Beyond));
}
