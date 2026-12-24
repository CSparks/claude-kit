//! The places share 1 reads more strictly than the JavaScript: for each, the input that got through there and ordinary
//! text of the same shape that still passes. The command strings are data and are never run.

mod common;

use kit_base::Env;
use kit_shell::command_leads::command_leads;
use kit_shell::data_command::is_data_command;
use kit_shell::git_subcommand::git_command;
use kit_shell::lead_command_walk::{lead_command_hits, nested_segments, substitutions, Call, Lead};
use kit_shell::runner_texts::{reading, runner_texts};
use kit_shell::shell_cwd::{command_cwd, command_cwds};
use kit_shell::shell_lexer::{lex, LexOptions, TokenKind};
use kit_shell::shell_options::join_continued;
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
    let repo = common::repo().to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR);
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
    assert_eq!(command_cwds(&format!("false && {moved}; rm a"), &repo, None, "bash", &env).len(), 2);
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
        assert_eq!(join_continued(text, shell), text, "{text:?}");
    }
    assert_eq!(join_continued("rm \\\n a.rs", "bash"), "rm  a.rs");
    assert_eq!(join_continued("rm `\n a.rs", "powershell"), "rm  a.rs");
    assert!(command_leads("ls # x \\\nrm a.rs").iter().any(|l| l.tool == "rm"));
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
