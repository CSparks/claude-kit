//! The links from a decision to the ones it replaces (scripts/decision-amends.mjs). `amends: KEY-D105#1` replaces one clause of
//! a decision that stays in force; `supersedes:` replaces a whole one.

use kit_base::jstext::{is_space, trim};
use kit_store::questions::js::collapse_space;

use crate::pattern::pattern;

const ALL: &str = "all";

/// The ids of a list written with commas or spaces.
pub fn ids(list: &str) -> Vec<String> {
    list.split(|c| is_space(c) || c == ',').filter(|id| !id.is_empty()).map(str::to_string).collect()
}

/// Both lists as one value, each id once.
pub fn joined(first: &str, second: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for id in ids(first).into_iter().chain(ids(second)) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out.join(" ")
}

/// The decisions an `amends:` value names.
pub fn amended(value: &str) -> Vec<String> {
    pattern!(r"([A-Z][A-Za-z0-9]*-D\d+)(?:#(\d+))?").captures_iter(value).map(|found| found[1].to_string()).collect()
}

/// Refuses a value that names no clause or decision, the decision itself, or one that is not there.
pub fn check(value: &str, own: &str, is_there: impl Fn(&str) -> bool) -> Result<(), String> {
    let is_named = |id: &String| pattern!(r"^[A-Z][A-Za-z0-9]*-D\d+(?:#\d+)?$").is_match(id);
    if let Some(bad) = ids(value).iter().find(|id| !is_named(id)) {
        return Err(format!("'{bad}' is not a clause reference (KEY-D####N, e.g. GG-D105#1, or a bare KEY-D###)"));
    }
    for id in amended(value) {
        if id == own {
            return Err(format!("{id} cannot amend itself"));
        }
        if !is_there(&id) {
            return Err(format!("amends {id}, which is not in the store"));
        }
    }
    Ok(())
}

/// A `supersedes:` value without the ids of `gone` and the scope in brackets after each, or without any for `all`; "" when
/// no decision is left in it.
pub fn without(value: &str, gone: &str) -> String {
    if trim(gone) == ALL {
        return String::new();
    }
    let kept = ids(gone).iter().fold(value.to_string(), |text, id| {
        kit_store::js::regex(&format!(r"{}(?:\s*\([^)]*\))?", regex::escape(id))).replace_all(&text, "").into_owned()
    });
    if pattern!(r"[A-Z][A-Za-z0-9]*-D\d+").is_match(&kept) { trim(&collapse_space(&kept)).to_string() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_names_clauses_and_decisions_that_are_there() {
        assert_eq!(amended("ZZ-D1#2, ZZ-D3"), ["ZZ-D1", "ZZ-D3"]);
        let check = |value: &str| check(value, "ZZ-D9", |id| id == "ZZ-D1");
        assert_eq!(check("ZZ-D1#2 ZZ-D1"), Ok(()));
        for (value, why) in [("ZZ-D1#x", "'ZZ-D1#x' is not"), ("ZZ-D9#1", "ZZ-D9 cannot amend"), ("ZZ-D2", "amends ZZ-D2, which")] {
            assert!(check(value).is_err_and(|said| said.starts_with(why)), "{value}");
        }
        assert_eq!(joined("a, b", "b c"), "a b c");
    }

    #[test]
    fn an_id_goes_with_the_scope_after_it() {
        assert_eq!(without("ZZ-D1 (the  roof), ZZ-D2", "ZZ-D1"), ", ZZ-D2");
        assert_eq!(without("ZZ-D1 (the roof) and more", "ZZ-D1"), "");
        assert_eq!(without("ZZ-D1 ZZ-D2", " all "), "");
    }
}
