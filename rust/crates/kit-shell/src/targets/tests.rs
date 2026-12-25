use kit_base::Env;

use super::blind_printer::prints_only;
use super::builds_run_args::launcher_problem;
use super::command_word::from_command_word_on;
use super::file_name_words::mask_file_names;
use super::powershell_parameter::{is_path_parameter, parameter_of};
use super::powershell_runs_code::runs_code;
use super::printer_substitutions::{heredoc_substitutions, substitution_bodies};

#[test]
fn printer_leads_only_print() {
    assert!(prints_only("echo git stash"));
    assert!(prints_only("if ! then printf x"));
    assert!(!prints_only("if true then printf x"));
    assert!(prints_only("case $x in stash*) echo hi"));
    assert!(!prints_only("git stash echo"));
    assert!(!prints_only(""));
}

#[test]
fn parameters_are_read_whole() {
    let found = parameter_of("-LiteralPath:C:/x").unwrap();
    assert_eq!((found.name.as_str(), found.value.as_deref()), ("literalpath", Some("C:/x")));
    assert!(is_path_parameter(&found.name));
    assert!(parameter_of("--path").is_none());
}

#[test]
fn powershell_code_is_seen_outside_quotes() {
    assert!(runs_code("Write-Host (Get-Item x)"));
    assert!(runs_code("\"$(x)\""));
    assert!(!runs_code("Write-Host '(x)' `( y"));
}

#[test]
fn command_word_follows_only_prefixes() {
    let words = [0_usize, 5];
    assert_eq!(from_command_word_on(&words, |at| *at, "A=1 \u{a0}cp").len(), 1);
    assert!(from_command_word_on(&words, |at| *at, "> out cp").first() == Some(&0));
}

#[test]
fn hyphenated_file_names_are_blanked() {
    assert_eq!(mask_file_names("cat copy-landing.mjs cp.sh remove-item"), "cat ____________.mjs cp.sh remove-item");
}

#[test]
fn substitutions_of_a_printer() {
    assert_eq!(substitution_bodies("echo '$(a)' \"$(b)\" `c` <(d)"), ["b", "c", "d"]);
    assert_eq!(heredoc_substitutions("'$(a \")\")' \\$(no)"), ["a \")\""]);
}

#[test]
fn a_launcher_takes_only_its_surface() {
    let env = Env::from_process();
    let cwd = env.temp_dir();
    let ok = ["builds", "--run", "\"cargo test\"", "--out", "target/a.txt", "--timeout=170"];
    assert_eq!(launcher_problem(&ok, &cwd, &env), "");
    assert!(launcher_problem(&["builds", "--run", "x", "--cwd=y"], &cwd, &env).contains("--cwd"));
    assert!(launcher_problem(&["builds", "--run", "x", "--limit", "1201"], &cwd, &env).contains("add --why"));
    assert!(launcher_problem(&["builds", "--run", "x", "--out", "../target/a"], &cwd, &env).contains("is not a path"));
    assert!(launcher_problem(&["builds"], &cwd, &env).contains("--run is missing"));
}
