use super::*;
use hook_core::testing::TempDir;

struct Fixture {
    temp: TempDir,
    root: String,
}

fn fixture() -> Fixture {
    let temp = TempDir::new("tree-delete");
    temp.write("src/a.rs", "fn main() {}\n");
    let root = resolve(Style::native(), &temp.path(""), &[]);
    Fixture { temp, root }
}

impl Fixture {
    fn hits(&self, command: &str, shell: &str) -> Vec<String> {
        tree_delete_targets(command, &self.root, &self.root, shell, &Env::from_process())
    }

    fn source(&self) -> String {
        resolve(Style::native(), &self.temp.path("src/a.rs"), &[])
    }
}

#[test]
fn a_delete_inside_the_checkout_is_found() {
    let f = fixture();
    for command in [
        "rm -rf src/a.rs",
        "rm \"target\\\" \" src/a.rs %X%\" \"",
        "echo x # 'a\nrm -rf src/a.rs\n# b'",
        "cat <<EOF\n'\nEOF\nrm -rf src/a.rs\ncat <<EOF\n'\nEOF",
        "echo $(true; rm -rf src/a.rs)",
        "cd src && del a.rs",
    ] {
        assert!(f.hits(command, "bash").contains(&f.source()), "{command:?}");
    }
    assert!(f.hits("$x = @'\na'\n'@; Remove-Item src/a.rs; $y = @'\n'\n'@", "powershell").contains(&f.source()));
    assert_eq!(f.hits("rm src/a.rs src/a.rs", "bash").len(), 1);
}

#[test]
fn a_line_that_cannot_be_split_targets_the_checkout_when_it_names_a_delete() {
    let f = fixture();
    assert_eq!(f.hits("rm 'src/a.rs", "bash"), [f.root.clone()]);
    assert!(f.hits("echo 'term", "bash").is_empty());
}

#[test]
fn a_delete_behind_a_wrapper_or_grouping_word_is_found() {
    let f = fixture();
    for command in [
        "sudo rm -rf src/a.rs",
        "command rm src/a.rs",
        "env A=1 rm src/a.rs",
        "A=1 rm src/a.rs",
        "timeout 5 rm -r src/a.rs",
        "if true; then rm src/a.rs; fi",
        "{ rm src/a.rs; }",
    ] {
        assert!(f.hits(command, "bash").contains(&f.source()), "{command:?}");
    }
}

#[test]
fn text_that_names_a_delete_without_running_one_passes() {
    let f = fixture();
    for command in [
        "echo rm src/a.rs",
        "sudo cat src/a.rs",
        "git rm src/a.rs",
        "grep -n rm src/a.rs",
        "ls src",
        "git commit -m \"$(cat <<'EOF'\nfix: it's done; rm old\nEOF\n)\"",
    ] {
        assert!(f.hits(command, "bash").is_empty(), "{command:?}");
    }
}

#[test]
fn build_output_outside_paths_and_expanded_operands_are_left_alone() {
    let f = fixture();
    for command in [
        "rm -rf target/debug",
        "rm -rf .git/index.lock",
        "rm /elsewhere/x",
        "rm -rf \"$S/out\"",
        "rm -rf ${S}/out",
        "rm -rf $(mktemp -d)/x",
        "del %TEMP%\\x.txt",
        "rm -rf ~/scratch",
        "cd \"$S\" && rm -rf out",
    ] {
        assert!(f.hits(command, "bash").is_empty(), "{command:?}");
    }
    let back = format!("cd \"$S\" && cd {} && rm -rf out", f.root.replace('\\', "/"));
    assert_eq!(f.hits(&back, "bash").len(), 1);
}
