//! A later notice of a turn lists what an earlier one did and is still unnamed: the newest notice is the whole list.

use hook_landed_notice::pending::{notice, Pending};

fn commit(sha: &str) -> Pending {
    Pending { repo: "repo".into(), sha: sha.into(), subject: format!("subject of {sha}") }
}

#[test]
fn a_later_notice_keeps_the_commits_an_earlier_one_listed() {
    let shas: Vec<String> = (0..10).map(|at| format!("{at}5583e25aa")).collect();
    let pending: Vec<Pending> = shas.iter().map(|sha| commit(sha)).collect();
    let listed: Vec<&str> = shas[1..].iter().map(String::as_str).collect();
    let text = notice(&pending, &listed).expect("one is new");
    for sha in &shas {
        assert!(text.contains(&sha[..8]), "{sha} missing from:\n{text}");
    }
    let all: Vec<&str> = shas.iter().map(String::as_str).collect();
    assert_eq!(notice(&pending, &all), None, "nothing new, nothing said");
}
