use super::as_named;

fn reads(cases: &[(&str, &str)]) {
    for (command, expected) in cases {
        assert_eq!(as_named(command), *expected, "{command}");
    }
}

#[test]
fn a_kit_that_leads_a_command_gives_way_to_the_command_it_runs() {
    reads(&[
        ("kit claims --done a.rs", "claims --done a.rs"),
        ("kit.exe t status X done --human", "t status X done --human"),
        ("KIT.EXE cap bug x", "cap bug x"),
        ("D:/dev/claude-kit/bin/kit.exe claims --release a", "claims --release a"),
        (r"C:\claude-kit-runtime\current\bin\kit.exe claims --release a", "claims --release a"),
        (r#""C:/Users/A B/.claude/claude-kit-runtime/62111ece/bin/kit.exe" claims --done a"#, "claims --done a"),
        (r#""$HOME/.claude/claude-kit-runtime/current/bin/kit.exe" t decide x"#, "t decide x"),
        (r"& 'C:\a (x86)\claude-kit-runtime\current\bin\kit.exe' claims --done a", "& claims --done a"),
        ("& kit builds --run 'cargo test'", "& builds --run 'cargo test'"),
        ("A=1 B='x y' kit t status X done", "A=1 B='x y' t status X done"),
        ("cmd /c kit claims --done a", "cmd /c claims --done a"),
        (r#"cmd /c "kit claims --done a""#, r#"cmd /c "claims --done a""#),
        (r#"cmd.exe /s /c "\"C:\a b\kit.exe\" claims --done a""#, r#"cmd.exe /s /c "C:/ab/claims --done a""#),
        ("bash -c 'cd x && kit claims --done a'", "bash -c 'cd x && claims --done a'"),
        (r#"powershell -Command "& 'kit.exe' t decide""#, r#"powershell -Command "& t decide""#),
        (r#"kit builds --run "kit claims --done a""#, r#"builds --run "claims --done a""#),
        ("cd x; kit t status X done | cat", "cd x; t status X done | cat"),
        ("(kit claims --done a)", "(claims --done a)"),
        (r#"echo "$(kit claims --done a)""#, r#"echo "$(claims --done a)""#),
        ("x=`kit claims --done a`", "x=`claims --done a`"),
        ("if true; then kit claims --done a; fi", "if true; then claims --done a; fi"),
        ("if ($x) {kit claims --done a}", "if ($x) {claims --done a}"),
        ("find . -exec kit claims --done {} \\;", "find . -exec claims --done {} \\;"),
        ("timeout 5 kit claims --done a", "timeout 5 claims --done a"),
        ("$x = kit claims --done a", "$x = claims --done a"),
        ("$x=kit claims --done a", "$x=claims --done a"),
        ("kit \\\n  claims --done a", "claims --done a"),
        ("k\\it claims --done a", "claims --done a"),
        ("k\"i\"t claims --done a", "claims --done a"),
        ("k`it claims --done a", "claims --done a"),
        ("2>/dev/null kit claims --done a", "2>/dev/null claims --done a"),
        ("kit-q.exe code x", "q code x"),
        ("kit-build.exe --kit C:/k --shim cargo test", "cargo test"),
    ]);
}

#[test]
fn a_kit_outside_the_kits_folders_keeps_its_folder() {
    reads(&[
        ("./kit q code x", "./q code x"),
        ("C:/k/kit.exe claims --release a", "C:/k/claims --release a"),
        (r#""C:/Program Files (x86)/kit.exe" claims --done a"#, "C:/ProgramFilesx86/claims --done a"),
        ("target/kit-q.exe code x", "target/q code x"),
        ("K=C:/k/kit.exe; $K claims --done a", "K=C:/k/kit.exe; $K/claims --done a"),
        ("$k = 'C:/k/kit.exe'; & $k claims --done a", "$k = 'C:/k/kit.exe'; & $k/claims --done a"),
    ]);
}

#[test]
fn a_line_after_an_unpaired_quote_is_read_too() {
    reads(&[("cat <<EOF > n\ndon't\nEOF\nkit claims --done a", "cat <<EOF > n\ndon't\nEOF\nclaims --done a")]);
}

#[test]
fn a_kit_that_may_be_an_operand_stays_and_its_command_is_added() {
    reads(&[
        ("sudo -u root kit claims --done a", "sudo -u root kit claims --done a\nclaims --done a"),
        ("xargs -0 rm ./kit t status", "xargs -0 rm ./kit t status\n./t status"),
        ("$(dirname x)/kit claims --done a", "$(dirname x)/kit claims --done a\n/claims --done a"),
        (r#"cmd /c "C:\a b\kit.exe" claims --done a"#, "cmd /c \"C:\\a b\\kit.exe\" claims --done a\nC:/ab/claims --done a"),
    ]);
}

#[test]
fn a_kit_that_leads_nothing_stays() {
    for command in [
        "rm -rf ./kit t",
        "rm -rf kit",
        "cd D:/dev/claude-kit && ls",
        "D:/dev/claude-kit t status",
        "git commit -m 'kit t status is read'",
        "git commit -m \"the kit t status is read\"",
        "cat kit",
        "kit",
        "kit; claims --done a",
        "bash -c 'rm -rf /kit'",
        "q code 'kit claims' --path x",
        "claims --done a",
    ] {
        assert_eq!(as_named(command), command);
    }
}

#[test]
fn text_of_any_shape_is_read_to_its_end() {
    for command in ["kit \"", "kit 'é", "\"kit", "kit \\\"é claims", "é`kit`é", "$kit=", "kit-build --kit", "kit \\", "`", "kit t \"$(kit"] {
        let _ = as_named(command);
    }
}
