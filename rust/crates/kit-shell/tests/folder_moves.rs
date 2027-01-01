//! Which folders each command of a line may run in. The command lines are data; none is run.

use kit_base::Env;
use kit_shell::folder_moves::folders_per_segment;
use kit_shell::hits::git_calls::git_calls;
use kit_shell::shell_segments::segments;

fn root() -> &'static str {
    if cfg!(windows) { "C:\\w\\game" } else { "/w/game" }
}

/// The folders of the last segment, each as its path below the start folder's parent; "?" for an unknown one. Every
/// folder but those named `gone` can be entered.
fn last(command: &str, shell: &str) -> Vec<String> {
    let env = Env::from_process();
    let parts = segments(command, shell).parts;
    let folders = folders_per_segment(command, &parts, root(), shell, &env, &|path| !path.ends_with("gone"));
    let base = root().trim_end_matches("game");
    folders
        .last()
        .expect("a segment")
        .iter()
        .map(|folder| folder.as_ref().map_or_else(|| "?".to_string(), |f| f.strip_prefix(base).unwrap_or(f).replace('\\', "/")))
        .collect()
}

#[test]
fn a_move_is_followed_and_a_group_is_left_again() {
    for (command, shell, expected) in [
        ("cd ../bevy && git push", "bash", vec!["bevy"]),
        ("cd sub; git status", "bash", vec!["game/sub"]),
        ("(cd ../bevy && git push)", "bash", vec!["bevy"]),
        ("(cd sub && cargo check) && git commit -m x", "bash", vec!["game"]),
        ("x=$(cd sub && pwd); git commit", "bash", vec!["game"]),
        ("pushd ../bevy; git push", "bash", vec!["bevy"]),
        ("pushd ../bevy; popd; git push", "bash", vec!["game"]),
        ("command cd ../bevy && git push", "bash", vec!["bevy"]),
        ("cd /d ../bevy && git push", "bash", vec!["bevy"]),
        ("Set-Location ..\\bevy; git push", "powershell", vec!["bevy"]),
        ("sl -Path ..\\bevy; git push", "powershell", vec!["bevy"]),
        ("Push-Location ..\\bevy; Pop-Location; git push", "powershell", vec!["game"]),
    ] {
        assert_eq!(last(command, shell), expected, "{command}");
    }
}

#[test]
fn a_move_that_cannot_be_told_gives_both_folders() {
    for (command, expected) in [
        ("cd ../bevy || git push", vec!["bevy", "game"]),
        ("cd ../gone; git push", vec!["gone", "game"]),
        ("true || cd ../bevy && git push", vec!["bevy", "game"]),
        ("false && cd ../bevy; git push", vec!["bevy", "game"]),
        ("cd ../bevy | cat; git push", vec!["bevy", "game"]),
        ("cd ../bevy & git push", vec!["bevy", "game"]),
        ("if x; then cd ../bevy; fi; git push", vec!["bevy", "game"]),
        ("{ cd ../bevy; }; git push", vec!["bevy", "game"]),
        ("cd \"$DIR\" && git push", vec!["?", "game"]),
        ("cd - && git push", vec!["?", "game"]),
        ("popd; git push", vec!["?", "game"]),
    ] {
        assert_eq!(last(command, "bash"), expected, "{command}");
    }
}

#[test]
fn a_git_call_is_given_once_for_each_folder_it_may_act_in() {
    let env = Env::from_process();
    let crate_dir = env!("CARGO_MANIFEST_DIR");
    let folders = |command: &str| -> Vec<String> {
        git_calls(command, "bash", crate_dir, &env).calls.into_iter().map(|c| c.dir.replace('\\', "/")).collect()
    };
    let here = crate_dir.replace('\\', "/");
    let src = format!("{here}/src");
    assert_eq!(folders("(cd src && cargo check) && git commit -m x"), vec![here.clone()]);
    assert_eq!(folders("cd src && git commit -m x"), vec![src.clone()]);
    assert_eq!(folders("cd src || git commit -m x"), vec![src.clone(), here.clone()]);
    assert_eq!(folders("cd src | cat; git -C deeper commit -m x"), vec![format!("{src}/deeper"), format!("{here}/deeper")]);
    assert_eq!(folders("cd nowhere-here; git commit -m x"), vec![here.clone()]);
}
