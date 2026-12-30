use super::second_reading;

fn text_of(command: &str) -> String {
    second_reading(command).map_or_else(|| command.to_string(), |reading| reading.text)
}

fn reads(cases: &[(&str, &str)]) {
    for (command, expected) in cases {
        assert_eq!(text_of(command), *expected, "{command}");
    }
}

/// The text stays and the line stands below it.
fn adds(cases: &[(&str, &str)]) {
    for (command, line) in cases {
        assert_eq!(text_of(command), format!("{command}\n{line}"), "{command}");
    }
}

#[test]
fn a_kit_that_leads_a_command_gives_way_to_the_command_it_runs() {
    reads(&[
        ("kit claims --done a.rs", "claims --done a.rs"),
        ("kit.exe t status X done --human", "t status X done --human"),
        ("KIT.EXE cap bug x", "cap bug x"),
        ("./kit q code x", "q code x"),
        ("C:/k/current/bin/kit.exe claims --release a", "claims --release a"),
        (r"C:\k\bin\kit.exe claims --release a", "claims --release a"),
        (r#""C:/Program Files (x86)/kit.exe" claims --done a"#, "claims --done a"),
        (r#""$HOME/.claude/current/bin/kit.exe" t decide x"#, "t decide x"),
        (r"& 'C:\my kit\kit.exe' claims --done a", "& claims --done a"),
        ("& kit builds --run 'cargo test'", "& builds --run 'cargo test'"),
        ("A=1 B='x y' kit t status X done", "A=1 B='x y' t status X done"),
        ("cmd /c kit claims --done a", "cmd /c claims --done a"),
        (r#"cmd /c "kit claims --done a""#, r#"cmd /c "claims --done a""#),
        (r#"cmd.exe /s /c "\"C:\a b\kit.exe\" claims --done a""#, r#"cmd.exe /s /c "claims --done a""#),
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
        ("K=C:/k/kit.exe; $K claims --done a", "K=C:/k/kit.exe; claims --done a"),
        ("$k = 'C:/k/kit.exe'; & $k claims --done a", "$k = 'C:/k/kit.exe'; & claims --done a"),
        ("2>/dev/null kit claims --done a", "2>/dev/null claims --done a"),
        ("kit-q.exe code x", "q code x"),
        ("bin/kit-build.exe --kit C:/k --shim cargo test", "cargo test"),
    ]);
}

#[test]
fn a_line_after_an_unpaired_quote_is_read_too() {
    reads(&[("cat <<EOF > n\ndon't\nEOF\nkit claims --done a", "cat <<EOF > n\ndon't\nEOF\nclaims --done a")]);
}

#[test]
fn a_kit_that_may_be_an_operand_stays_and_its_command_is_added() {
    adds(&[
        ("sudo -u root kit claims --done a", "claims --done a"),
        ("xargs -0 rm ./kit t status", "t status"),
        ("$(dirname x)/kit claims --done a", "claims --done a"),
        (r#"cmd /c "C:\a b\kit.exe" claims --done a"#, "claims --done a"),
    ]);
}

#[test]
fn a_word_that_runs_something_is_never_taken_out() {
    adds(&[
        (r#""$(git reset --hard)/claude-kit/bin/kit" t x"#, "t x"),
        (r#"kit-build --kit "$(cmd)" cargo test"#, "cargo test"),
        ("k`it claims --done a", "claims --done a"),
    ]);
    for command in ["kit-build --kit `cmd` --shim cargo test", "kit-build --node <(cmd) cargo test", "kit-build --node >(cmd) cargo test"] {
        assert!(text_of(command).contains("(cmd)") || text_of(command).contains("`cmd`"), "{command}: {}", text_of(command));
    }
}

#[test]
fn a_kit_inside_what_the_kits_own_word_runs_is_read_too() {
    for command in [
        r#"kit-build --kit "$(kit claims --release a)" cargo test"#,
        r#""$(kit claims --release a)/kit" t x"#,
        r#"sudo -u root kit builds --run "kit claims --release a""#,
    ] {
        let read = text_of(command);
        assert!(read.contains("claims --release a") && !read.contains("kit claims"), "{command}: {read}");
    }
}

#[test]
fn a_reading_names_each_program_it_took_for_the_kit() {
    let programs = |command: &str| second_reading(command).expect("a reading").programs;
    assert_eq!(programs(r"kit t x; 'C:\a b\kit.exe' q x"), ["kit", "C:/a b/kit.exe"]);
    assert_eq!(programs("K=D:/x/kit; $K t x"), ["$K/"]);
}

#[test]
fn a_kit_that_leads_nothing_has_no_second_reading() {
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
        assert_eq!(second_reading(command), None, "{command}");
    }
}

#[test]
fn text_of_any_shape_is_read_to_its_end() {
    for command in ["kit \"", "kit 'é", "\"kit", "kit \\\"é claims", "é`kit`é", "$kit=", "kit-build --kit", "kit \\", "`", "kit t \"$(kit"] {
        let _ = second_reading(command);
    }
}
