//! A search of a file named relative to a folder the command's own `cd` chose (KIT-T2343).

use hook_core::testing::{TempDir, TestCall};
use hook_query_gate::JUDGE as CHECK;
use serde_json::json;

/// `C:\a b` as Git Bash writes it, `/c/a b`.
fn posix(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    match slashed.split_once(":/") {
        Some((drive, rest)) => format!("/{}/{rest}", drive.to_ascii_lowercase()),
        None => slashed,
    }
}

#[test]
fn a_file_outside_every_repo_is_read_through_a_cd_that_surely_ran() {
    let temp = TempDir::new("query-gate-cd");
    // This crate's folder: inside an adopted repository.
    let repo = env!("CARGO_MANIFEST_DIR");
    temp.write("outside biz/n50.md", "x\n");
    let cd = format!("cd \"{}\"", posix(&temp.path("outside biz")));
    let grep = r#"grep -oE 'https?://[^ )>\"]+' n50.md"#;
    let refused = |command: String| {
        let call = TestCall::new(json!({
            "hook_event_name": "PreToolUse", "tool_name": "Bash", "session_id": "S1", "cwd": repo,
            "tool_input": { "command": command },
        }))
        .cwd(repo)
        .env("CLAUDE_KIT_SEARCH_LOG_DIR", &temp.path("log"))
        .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"));
        call.run(CHECK).expect("never a fault").is_refusal()
    };
    let reported = format!("{cd}; {grep} | sort -u | head -60; ls ../biz-photos-1");
    assert!(!refused(reported), "the reported command");
    // KIT-T2346: a scratch file read through a first-line variable, a program run later in the line.
    let set = format!("S=\"{}\"", temp.path("outside biz").replace('\\', "/"));
    // The reported line, its heredoc and arguments as sent.
    let script = "import sys,urllib.request,urllib.parse,urllib.error,json,time\nfor c in sys.argv[1:]:\n    p=dict(action='query',format='json',list='categorymembers',cmtitle='Category:'+c,cmlimit=60,cmtype='file|subcat')\n    r=urllib.request.Request('https://commons.wikimedia.org/w/api.php?'+urllib.parse.urlencode(p),headers={'User-Agent':'reference-image-client/1.0'})\n    try: j=json.loads(urllib.request.urlopen(r,timeout=25).read())\n    except urllib.error.HTTPError as e: print('##',c,'HTTP',e.code,e.headers.get('Retry-After')); time.sleep(8); continue\n    m=j['query']['categorymembers']; print('##',c,len(m))\n    for x in m[:45]: print('  ',x['title'].encode('ascii','replace').decode()[:120])\n    time.sleep(3)";
    let whole = format!("{set}\nhead -c 600 \"$S/n50.md\"; echo\ncat > \"$S/c.py\" <<'EOF'\n{script}\nEOF\npython -I \"$S/c.py\" \"Gable dormers in the United States\" \"Steel doors\"");
    assert!(!refused(whole), "the reported read");
    assert!(refused(format!("{set}\nfor i in 1 2; do head -c 600 \"$S/n50.md\"; unset S; done")), "read again after a change");
    assert!(refused(format!("{set}\npython -I c.py\nhead -c 600 \"$S/n50.md\"")), "run before the read");
    // A loop behind the `cd` that changes no folder: the reported command, its names shortened.
    let looped = r#"for f in Practice.png Aerial.png; do grep -o "href=\"[^\"]*$f\"" n50.md | head -1; done"#;
    assert!(!refused(format!("{cd}; {looped}")), "the reported loop");
    let back = format!("cd \"{}\"", posix(repo));
    for got_through in [
        looped.to_string(),
        format!("for f in a b; do {cd}; done; {grep}"),
        format!("{cd}; for f in a b; do {grep}; {back}; done"),
        format!("{cd}; for f in a b; do {back}; done; {grep}"),
        format!("{cd}; for f in a b; do pushd \"{}\"; done; {grep}", posix(repo)),
        format!("{cd}; for f in a b; do eval '{back}'; done; {grep}"),
        format!("{cd}; for f in a b; do if true; then {back}; fi; done; {grep}"),
        format!("ls | for f in a b; do {cd}; done; {grep}"),
    ] {
        assert!(refused(got_through.clone()), "{got_through:?}");
    }
    for got_through in [format!("ls |\n{cd}; {grep}"), format!("false &&\n{cd}; {grep}"), grep.to_string()] {
        assert!(refused(got_through.clone()), "{got_through:?}");
    }
}
