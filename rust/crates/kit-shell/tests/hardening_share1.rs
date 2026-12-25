//! The places share 1 reads more strictly than the JavaScript: for each, the input that got through there and ordinary
//! text of the same shape that still passes. The command strings are data and are never run.

use kit_base::Env;
use kit_shell::command_leads::command_leads;
use kit_shell::continued_lines::join_continued;
use kit_shell::data_command::is_data_command;
use kit_shell::git_subcommand::git_command;
use kit_shell::judges::search_outside::resolved_segments;
use kit_shell::lead_command_walk::{lead_command_hits, nested_segments, substitutions, Call, Lead};
use kit_shell::runner_texts::{reading, runner_texts};
use kit_shell::shell_cwd::{command_cwd, command_cwd_each};
use kit_shell::shell_lexer::{lex, LexOptions, TokenKind};
use kit_shell::shell_segments::{inert_text, segments};
use kit_shell::source_path::{is_generated_path, is_source_path};

fn comments(text: &str, shell: &str) -> usize {
    lex(text, LexOptions::shell(shell)).tokens.iter().filter(|t| t.kind == TokenKind::Comment).count()
}

fn texts(name: &str, words: &[&str]) -> Vec<String> {
    runner_texts(name, words, "bash", false).into_iter().map(|r| r.text).collect()
}

struct Removals;

impl Lead for Removals {
    type Hit = String;

    fn is_lead(&self, name: &str, _rest: &[String]) -> bool {
        name == "rm"
    }

    fn hits_of(&mut self, words: &[String], _call: &Call) -> Vec<String> {
        vec![words.join(" ")]
    }

    fn too_many(&mut self, _call: &Call) -> Vec<String> {
        vec!["cut".to_string()]
    }
}

fn removals(text: &str) -> Vec<String> {
    lead_command_hits(text, "bash", &mut Removals)
}

/// A folder inside the repository, written as the native paths are.
fn repository() -> String {
    let named = std::env::var("KIT_COMPARE_REPO");
    named.unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_string()).replace('/', std::path::MAIN_SEPARATOR_STR)
}

#[test]
fn a_hash_after_a_substitution_or_a_non_ascii_blank_starts_no_comment() {
    for got_through in ["echo $(a)# rm x.rs", "echo `a`# rm x.rs", "echo a\u{a0}# rm x.rs"] {
        assert_eq!(comments(got_through, "bash"), 0, "{got_through}");
    }
    for harmless in ["echo a # note", "(a)# note", "ls;# note", "x=`# note`"] {
        assert_eq!(comments(harmless, "bash"), 1, "{harmless}");
    }
    assert_eq!(comments("Get-Item a\u{a0}# note", "powershell"), 1);
}

#[test]
fn a_here_string_is_cut_for_powershell_only() {
    let commit = "git commit -m @'\nrm x.rs\n'@";
    assert_eq!(inert_text(commit, "bash"), commit);
    assert_eq!(inert_text(commit, ""), commit);
    assert_eq!(inert_text(commit, "powershell"), "git commit -m ''");
}

#[test]
fn a_heredoc_body_that_can_be_handed_on_stays() {
    for got_through in [
        "cat <<'EOF' \\\n| bash\nrm x.rs\nEOF",
        "cat <<'EOF' >(bash)\nrm x.rs\nEOF",
        "{ cat <<'EOF'\nrm x.rs\nEOF\n} | bash",
        "(cat <<'EOF'\nrm x.rs\nEOF\n) | bash",
        "x=$(cat <<'EOF'\nrm x.rs\nEOF\n); eval \"$x\"",
        "for i in 1; do cat <<'EOF'\nrm x.rs\nEOF\ndone | sh",
    ] {
        assert!(inert_text(got_through, "bash").contains("rm x.rs"), "{got_through}");
    }
    for harmless in [
        "cat > notes.md <<'EOF'\nit's done\nEOF",
        "git commit -F - <<'EOF' && echo ok\nit's done\nEOF",
        "(cd sub); cat > notes.md <<'EOF'\nit's done\nEOF",
        "if true; then echo; fi; t notes X <<'EOF'\nit's done\nEOF",
    ] {
        assert!(!inert_text(harmless, "bash").contains("it's done"), "{harmless}");
    }
}

#[test]
fn an_interpreter_that_may_read_stdin_takes_no_data() {
    assert!(!is_data_command(&["node", "-r", "./a.js", "-"]));
    assert!(!is_data_command(&["python", "-m", "tool.py"]));
    assert!(is_data_command(&["node", "--no-warnings", "t.mjs", "note"]));
}

#[test]
fn shell_options_are_read_as_bash_reads_them() {
    assert_eq!(texts("bash", &["-lc", "-x", "'rm a.rs'"]), ["rm a.rs"]);
    assert_eq!(texts("bash", &["-c", "-o", "pipefail", "'rm a.rs'"]), ["rm a.rs"]);
    assert_eq!(texts("bash", &["--rcfile", "x", "+x", "-co", "errexit", "'rm a.rs'"]), ["rm a.rs"]);
    // Not an option `sh` has: unread, and the words are still handed over.
    assert_eq!(texts("sh", &["--command", "x"]), ["--command x"]);
    assert!(reading("sh", &["--command", "x"], "bash", false).unread);
    assert!(reading("bash", &["--odd", "-c", "ls"], "bash", false).unread);
    assert!(reading("bash", &["-c"], "bash", false).unread);
    for harmless in [&["build.sh", "-c"][..], &["-x", "build.sh"], &["--norc", "script.sh"]] {
        let found = reading("bash", harmless, "bash", false);
        assert!(found.runs.is_empty() && !found.unread, "{harmless:?}");
    }
    assert_eq!(texts("su", &["--command='rm a.rs'"]), ["rm a.rs"]);
}

#[test]
fn powershell_parameters_are_read_by_any_prefix() {
    for spelled in ["-c", "-Com", "-COMMAND", "/c", "--command"] {
        assert_eq!(texts("pwsh", &["-NoProfile", spelled, "rm", "a.rs"]), ["rm a.rs"], "{spelled}");
    }
    assert_eq!(texts("powershell", &["-ExecutionPolicy", "Bypass", "\"rm a.rs\""]), ["rm a.rs"]);
    // "rm a.rs" in UTF-16LE.
    assert_eq!(texts("pwsh", &["-enc", "cgBtACAAYQAuAHIAcwA="]), ["rm a.rs"]);
    assert!(reading("pwsh", &["-EncodedCommand", "!!"], "bash", false).unread);
    assert!(reading("pwsh", &["-Zzz", "x"], "bash", false).unread);
    let script = reading("pwsh", &["-NoProfile", "-File", "build.ps1"], "bash", false);
    assert!(script.runs.is_empty() && !script.unread);
}

#[test]
fn a_climb_out_of_a_build_folder_is_judged_where_it_lands() {
    let env = Env::from_process();
    for got_through in ["target/../src/a.rs", "D:\\x\\node_modules\\..\\src\\a.rs", "/dev/../src/a.rs"] {
        assert!(!is_generated_path(got_through, &env), "{got_through}");
        assert!(is_source_path(got_through, &env), "{got_through}");
    }
    assert!(is_generated_path("target/debug/../release/a.rs", &env));
    assert!(!is_source_path("src/../target/a.rs", &env));
}

#[test]
fn a_cd_that_may_not_have_moved_the_shell_is_judged_in_the_repository() {
    let env = Env::from_process();
    let repo = repository();
    let outside = env.temp_dir();
    let moved = format!("cd '{}'", outside.replace('\\', "/"));
    let at = |command: &str| command_cwd(command, &repo, None, "bash", &env);
    for got_through in [format!("{moved} | cat"), format!("{moved} & rm a"), format!("false && {moved}; rm a")] {
        assert_eq!(at(&got_through), repo, "{got_through}");
    }
    assert_eq!(at(&format!("ls || {moved}")), repo);
    for harmless in [format!("{moved} && rm a"), format!("{moved}; rm a"), format!("mkdir x && {moved} && rm a")] {
        assert_ne!(at(&harmless), repo, "{harmless}");
    }
}

#[test]
fn a_pipe_away_from_the_cd_leaves_the_folder_it_chose() {
    let env = Env::from_process();
    let repo = repository();
    let moved = format!("cd '{}'", env.temp_dir().replace('\\', "/"));
    let each = |command: &str| command_cwd_each(command, &segments(command, "bash").parts, &repo, "bash", &env);
    for harmless in [
        format!("{moved}; grep -oE x n.md | sort -u | head -60; ls ../y"),
        format!("{moved} && grep x n.md | head"),
        format!("ls | head; {moved}; grep x n.md"),
    ] {
        let grep = segments(&harmless, "bash").parts.iter().position(|p| p.text.contains("grep")).expect("a grep");
        assert_ne!(each(&harmless)[grep], repo, "{harmless}");
    }
    for got_through in [
        format!("ls |\n{moved}; rm a"),
        format!("ls | # why\n\n{moved}; rm a"),
        format!("ls |\n{moved}\nrm a"),
        format!("false &&\n{moved}; rm a"),
    ] {
        assert_eq!(command_cwd(&got_through, &repo, None, "bash", &env), repo, "{got_through}");
    }
    for got_through in [format!("ls | {moved}; rm a"),format!("false && {moved} && ls | cat; rm a")] {
        assert_eq!(command_cwd(&got_through, &repo, None, "bash", &env), repo, "{got_through}");
    }
}

#[test]
fn a_value_that_may_not_be_the_literal_is_left_unexpanded_for_a_read() {
    let last = |command: &str| resolved_segments(&segments(command, "bash"), "bash").pop().expect("a segment");
    assert!(last("S=/t/scratch\nhead -5 \"$S/x.log\"").contains("/t/scratch/x.log"));
    // A program run after the read cannot change what the read was given (KIT-T2346); one run before it might.
    let then_run = "S=\"/t/a b\"\nhead -c 600 \"$S/x.json\"; echo\ncat > \"$S/c.py\" <<'EOF'\nimport json\nEOF\npython -I \"$S/c.py\"";
    let read = resolved_segments(&segments(then_run, "bash"), "bash");
    assert!(read.iter().any(|s| s.contains("head -c 600 \"/t/a b/x.json\"")), "{read:?}");
    assert!(!last("S=/t; python y.py; head $S/x").contains("/t/x"), "run before the read");
    for got_through in [
        "S=/t; for S in src; do true; done; head $S/x",
        "S=/t; select S in src; do break; done; head $S/x",
        "S=/t; read S; head $S/x",
        "S=/t; mapfile S; head $S/x",
        "S=/t; printf -v S src; head $S/x",
        "S=/t; unset S; head $S/x",
        "S=/t; eval 'S=src'; head $S/x",
        "S=/t; source ./env.sh; head $S/x",
        "false && S=/t; head $S/x",
        "true || S=/t; head $S/x",
        "S=/t | cat; head $S/x",
        "(S=/t); head $S/x",
        "if false; then S=/t; fi; head $S/x",
        "{ S=/t; } & head $S/x",
        // Text after the read that runs before the read runs again.
        "S=/t; while true; do head $S/x; read S; done",
        "S=/t; for i in 1 2; do head $S/x; unset S; done",
        "S=/t; until head $S/x; do read S; done",
        "f() { head $S/x; }; S=/t; f; unset S; f",
    ] {
        let every = resolved_segments(&segments(got_through, "bash"), "bash");
        assert!(!every.iter().any(|s| s.contains("/t/x")), "{got_through}: {every:?}");
        assert!(!last(got_through).contains("/t/x"), "{got_through}: {}", last(got_through));
    }
}

#[test]
fn nesting_past_the_limit_is_said() {
    let deep = "echo $(echo $(echo $(echo $(echo $(rm a)))))";
    assert!(removals(deep).contains(&"cut".to_string()));
    assert!(nested_segments(deep, "bash").iter().any(|s| s.cut));
    assert_eq!(removals("echo $(echo $(rm a))"), ["rm a"]);
    assert!(nested_segments("echo $(date)", "bash").iter().all(|s| !s.cut));
}

#[test]
fn an_escaped_command_word_is_judged_by_either_reading() {
    for got_through in ["r\\m a.rs", "sudo r\\m a.rs", "r\\\nm a.rs", "bash -c 'r\\m a.rs'"] {
        assert_eq!(removals(got_through), ["rm a.rs"], "{got_through}");
    }
    assert_eq!(removals("C:\\tools\\rm.exe a.rs").len(), 1);
    assert!(removals("echo r\\m").is_empty());
    assert!(command_leads("r\\m a.rs").iter().any(|l| l.tool == "rm"));
}

#[test]
fn a_line_that_does_not_continue_is_not_joined_to_the_next() {
    for (text, shell) in [("# note \\\nrm a.rs", "bash"), ("ls # c:\\\nrm a.rs", "bash"), ("a \\\\\nrm a.rs", "bash"),
        ("rm `#`\nsrc/a.rs", "powershell"), ("rm a.rs`\n-Force", "powershell")]
    {
        assert_eq!(join_continued(text, shell).text, text, "{text:?}");
    }
    assert_eq!(join_continued("rm \\\n a.rs", "bash").text, "rm  a.rs");
    assert_eq!(join_continued("rm `\n a.rs", "powershell").text, "rm  a.rs");
    assert!(command_leads("ls # x \\\nrm a.rs").iter().any(|l| l.tool == "rm"));
}

#[test]
fn a_quoted_or_escaped_option_is_the_option_and_an_expansion_in_its_place_is_unread() {
    assert_eq!(texts("bash", &["\"-c\"", "'rm a.rs'"]), ["rm a.rs"]);
    assert_eq!(texts("bash", &["\\-c", "'rm a.rs'"]), ["rm a.rs"]);
    assert_eq!(texts("pwsh", &["\"-Command\"", "rm", "a.rs"]), ["rm a.rs"]);
    assert_eq!(texts("su", &["\"-c\"", "'rm a.rs'"]), ["rm a.rs"]);
    assert_eq!(removals("\"bash\" -c 'rm a.rs'"), ["rm a.rs"]);
    for got_through in [&["$FLAGS", "a.sh"][..], &["\"$1\"", "rm a.rs"]] {
        assert!(reading("bash", got_through, "bash", false).unread, "{got_through:?}");
    }
    for harmless in [&["\"$dir/build.sh\""][..], &["build.sh", "$1"], &["\"$S\""]] {
        assert!(!reading("bash", harmless, "bash", false).unread, "{harmless:?}");
    }
}

#[test]
fn only_the_printing_trace_flags_leave_an_interpreter_taking_data() {
    for got_through in ["--trace-event-file-pattern", "--trace-event-categories"] {
        assert!(!is_data_command(&["node", got_through, "x", "t.mjs"]), "{got_through}");
    }
    assert!(is_data_command(&["node", "--trace-warnings", "t.mjs"]));
}

#[test]
fn a_line_is_joined_past_heredocs_and_quoted_hashes() {
    for (text, shell, joined) in [
        ("echo ' #' \\\n&& r\\\nm a.rs", "bash", "echo ' #' && rm a.rs"),
        ("cat <<'EOF' && r\\\nm a.rs\nx \\\nEOF\n", "bash", "cat <<'EOF' && rm a.rs\nx \\\nEOF\n"),
        ("cat <<'EOF'\nx \\\nEOF\nr\\\nm a.rs", "bash", "cat <<'EOF'\nx \\\nEOF\nrm a.rs"),
        ("rm `\r\n a.rs", "powershell", "rm  a.rs"),
    ] {
        let found = join_continued(text, shell);
        assert_eq!((found.text.as_ref(), found.unread), (joined, false), "{text:?}");
    }
    assert!(join_continued("rm a.rs`\n-Force", "powershell").unread);
}

#[test]
fn an_option_name_glued_to_its_letter_is_unread_and_the_command_still_found() {
    for got_through in [&["-onoglob", "-c", "'rm a.rs'"][..], &["-coerrexit", "'rm a.rs'"]] {
        let found = reading("zsh", got_through, "bash", false);
        assert!(found.unread && found.runs.iter().any(|r| r.text == "rm a.rs"), "{got_through:?}");
    }
    let harmless = reading("bash", &["-oc", "pipefail", "'rm a.rs'"], "bash", false);
    assert!(!harmless.unread && harmless.runs[0].text == "rm a.rs");
}

#[test]
fn a_here_string_that_can_be_handed_on_stays() {
    for got_through in [
        "echo @'\nrm x.rs\n'@ | iex",
        "echo @'\nrm x.rs\n'@ `\n| iex",
        "(echo @'\nrm x.rs\n'@\n) | iex",
        "& {\n  echo @'\nrm x.rs\n'@\n} | iex",
    ] {
        assert!(inert_text(got_through, "powershell").contains("rm x.rs"), "{got_through:?}");
    }
    let harmless = "git commit -m @'\nit's done\n'@; git push";
    assert_eq!(inert_text(harmless, "powershell"), "git commit -m ''; git push");
}

#[test]
fn one_reading_answers_every_segment_as_one_reading_each_does() {
    let env = Env::from_process();
    let repo = repository();
    let temp = env.temp_dir().replace('\\', "/");
    for command in [
        format!("cd '{temp}' && ls; rm a"),
        format!("ls; cd '{temp}'; ls && cd .. && ls | cat; rm a"),
        format!("(cd '{temp}' && ls); rm a"),
        "mkdir -p made && cd made && ls; cd ..; ls".to_string(),
        "ls | head".to_string(),
    ] {
        let parts = segments(&command, "bash").parts;
        let each = command_cwd_each(&command, &parts, &repo, "bash", &env);
        let one: Vec<String> = (0..parts.len()).map(|at| command_cwd(&command, &repo, Some(at), "bash", &env)).collect();
        assert_eq!(each, one, "{command}");
    }
}

#[test]
fn a_cd_in_a_background_list_a_group_or_a_compound_leaves_the_repository_judged() {
    let env = Env::from_process();
    let repo = repository();
    let to = format!("cd '{}'", env.temp_dir().replace('\\', "/"));
    let at = |command: &str, start: &str, upto| command_cwd(command, start, upto, "bash", &env);
    for got_through in [
        format!("{to} && ls & rm a"),
        format!("(true; {to}; ls); rm a"),
        format!("if false; then true; {to}; fi; rm a"),
    ] {
        assert_eq!(at(&got_through, &repo, None), repo, "{got_through}");
    }
    let into = format!("(cd '{}' && rm a)", repo.replace('\\', "/"));
    assert_eq!(at(&into, &env.temp_dir(), Some(1)), repo);
    // Past a group, a compound or a PowerShell group the folder left behind is still judged.
    for got_through in [
        format!("{to} | cat; rm a"),
        format!("while true; do {to}; done; rm a"),
        format!("x=\"a\\\"b\"; ({to}); rm a"),
        format!("! while false; do {to}; done; rm a"),
    ] {
        assert_eq!(at(&got_through, &repo, None), repo, "{got_through}");
    }
    assert_eq!(command_cwd(&format!("({to}); rm a"), &repo, None, "powershell", &env), repo);
    // The ordinary lines read as before.
    for harmless in [
        format!("{to} && cargo test"),
        format!("{to}; git status"),
        format!("{to} && git commit -m \"$(date)\" 2>&1"),
        format!("{to} && cat > a.md <<'EOF'\n| a | (b) | if\nEOF"),
    ] {
        assert_ne!(at(&harmless, &repo, None), repo, "{harmless}");
    }
}

#[test]
fn a_word_with_an_expansion_in_option_position_is_unread_unless_it_names_a_file() {
    for got_through in ["bash ${X:--c} 'rm a.rs'", "bash $(echo -c) 'rm a.rs'", "bash `echo -c` 'rm a.rs'",
        "bash \"$S\"$F 'rm a.rs'", "bash -c$X 'rm a.rs'", "pwsh \"$F\" 'rm a.rs'"]
    {
        assert!(removals(got_through).contains(&"cut".to_string()), "{got_through}");
    }
    for harmless in ["bash \"$S\"", "bash $S/build.sh", "bash \"${DIR}/x.sh\" a", "pwsh $env:TEMP\\x.ps1",
        "bash -c 'echo $?; ls'", "bash -c \"echo $HOME\"", "bash x.sh $1"]
    {
        assert!(removals(harmless).is_empty(), "{harmless}");
    }
}

#[test]
fn a_powershell_here_string_inside_any_open_bracket_stays() {
    for got_through in [
        "&{echo @'\nrm x.rs\n'@\n}|iex",
        "iex(echo @'\nrm x.rs\n'@\n)",
        "$a[0]=@(echo @'\nrm x.rs\n'@\n)",
    ] {
        assert!(inert_text(got_through, "powershell").contains("rm x.rs"), "{got_through:?}");
    }
    let harmless = "if ($a) { git status }; # (open\ngit commit -m @'\nit's (done\n'@";
    assert!(!inert_text(harmless, "powershell").contains("it's"));
}

#[test]
fn an_option_not_modelled_stays_unread_without_a_command() {
    assert!(reading("bash", &["--odd", "script.sh"], "bash", false).unread);
    assert!(reading("pwsh", &["-Zzz"], "bash", false).unread);
}

#[test]
fn a_git_subcommand_is_read_past_its_escapes_and_quotes() {
    for got_through in ["ch\\eckout", "che\"ck\"out", "ch`eckout"] {
        assert_eq!(git_command(&[got_through]).sub, "checkout", "{got_through}");
    }
    let harmless = git_command(&["-C", "D:\\dev\\x", "log", "a\\b"]);
    assert_eq!((harmless.sub.as_str(), harmless.args), ("log", vec!["a\\b".to_string()]));
}

#[test]
fn an_escaped_quote_in_an_ansi_string_hides_no_substitution() {
    assert_eq!(substitutions("echo $'it\\'s' $(rm a)", "bash"), ["rm a"]);
    assert!(substitutions("echo 'a $(rm a)'", "bash").is_empty());
    assert_eq!(segments("echo $'a b'", "bash").parts.len(), 1);
}
