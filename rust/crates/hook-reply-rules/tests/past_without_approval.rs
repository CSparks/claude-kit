//! A report of a past act done without his approval asks nothing (KIT-T2382). The port alone.

use hook_reply_rules::prose_ask::prose_asks;

#[test]
fn a_past_act_without_his_approval_is_no_ask() {
    for sentence in [
        "The light-version agent ran two full test suites (420 tests, 89 seconds) without your approval, because its test filter matched every name.",
        "It pushed the change without Chris's sign-off.",
    ] {
        assert_eq!(prose_asks(sentence), Vec::<String>::new(), "{sentence}");
    }
}

#[test]
fn what_still_waits_on_him_is_still_an_ask() {
    for sentence in [
        "This needs your approval.",
        "The push is blocked without your approval.",
        "The landing stays parked without your sign-off.",
        "I cannot run the suite without your approval.",
        "The agent stopped and can't go on without your approval.",
    ] {
        assert!(!prose_asks(sentence).is_empty(), "{sentence}");
    }
}
