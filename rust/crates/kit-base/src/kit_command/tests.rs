use super::second_reading;

fn text_of(command: &str) -> String {
    second_reading(command).map_or_else(|| command.to_string(), |reading| reading.text)
}

/// Each case is the expected reading: `¶` is where the line break is put in, and the command is the case without it.
fn reads(cases: &[&str]) {
    for case in cases {
        assert_eq!(text_of(&case.replace('¶', "")), case.replace('¶', "\n"), "{case}");
    }
}

#[test]
fn a_command_the_kit_runs_starts_a_line_of_its_own() {
    reads(&[
        "kit ¶claims --done a.rs",
        "kit.exe ¶t status X done --human",
        "KIT.EXE ¶cap bug x",
        "./kit ¶q code x",
        "C:/k/current/bin/kit.exe ¶claims --release a",
        r"C:\k\bin\kit.exe ¶claims --release a",
        r#""C:/Program Files (x86)/kit.exe" ¶claims --done a"#,
        r#""$HOME/.claude/current/bin/kit.exe" ¶t decide x"#,
        r"& 'C:\my kit\kit.exe' ¶claims --done a",
        "& kit ¶builds --run 'cargo test'",
        "A=1 B='x y' kit ¶t status X done",
        "cmd /c kit ¶claims --done a",
        r#"cmd /c "kit ¶claims --done a""#,
        r#"cmd /c "C:\a b\kit.exe" ¶claims --done a"#,
        r#"cmd.exe /s /c "\"C:\a b\kit.exe\" ¶claims --done a""#,
        "bash -c 'cd x && kit ¶claims --done a'",
        r#"powershell -Command "& 'kit.exe' ¶t decide""#,
        r#"kit ¶builds --run "kit ¶claims --done a""#,
        "cd x; kit ¶t status X done | cat",
        "(kit ¶claims --done a)",
        r#"echo "$(kit ¶claims --done a)""#,
        "x=`kit ¶claims --done a`",
        "if true; then kit ¶claims --done a; fi",
        "if ($x) {kit ¶claims --done a}",
        "find . -exec kit ¶claims --done {} \\;",
        "timeout 5 kit ¶claims --done a",
        "$x = kit ¶claims --done a",
        "$x=kit ¶claims --done a",
        "kit \\\n  ¶claims --done a",
        "k\\it ¶claims --done a",
        "k\"i\"t ¶claims --done a",
        "k`it ¶claims --done a",
        "K=C:/k/kit.exe; $K ¶claims --done a",
        "$k = 'C:/k/kit.exe'; & $k ¶claims --done a",
        "2>/dev/null kit ¶claims --done a",
        "bin/kit-build.exe --kit C:/k --shim ¶cargo test",
        "sudo -u root kit ¶claims --done a",
        "xargs -0 rm ./kit ¶t status",
        "$(dirname x)/kit ¶claims --done a",
        "cat <<EOF > n\ndon't\nEOF\nkit ¶claims --done a",
        "cat <<EOF > n\ndon't\nEOF\nsudo -u x kit ¶claims --done a",
        "# don't\nenv -i kit ¶t status X done",
        "# don't\n$(dirname x)/kit ¶claims --done a",
        "# don't\nsudo -u x kit ¶claims --done 'a b'",
        "# don't\n$(dirname x)/kit ¶claims --done 'a b'",
    ]);
    assert_eq!(text_of("kit-q.exe code x"), "kit-q.exe \nq code x");
}

#[test]
fn a_kit_inside_what_the_kits_own_word_runs_is_read_too() {
    reads(&[
        r#""$(kit ¶claims --release a)/kit" ¶t x"#,
        r#"sudo -u root kit ¶builds --run "kit ¶claims --release a""#,
        r#""$(git reset --hard)/claude-kit/bin/kit" ¶t x"#,
        "kit-build --kit $(cmd) ¶cargo test",
        "kit-build --node <(cmd) --shim ¶cargo test",
    ]);
    let read = text_of(r#"kit-build --kit "$(kit claims --release a)" cargo test"#);
    assert!(["claims --release a)", "cargo test"].iter().all(|start| read.lines().any(|line| line.starts_with(start))), "{read}");
}

/// Whatever the line looks like, taking the line breaks out again gives the line that was sent.
#[test]
fn nothing_is_taken_out_of_the_line() {
    let kits = ["kit", "\"${X}/kit\"", "${X}/kit", "$(git reset --hard)/kit", "\"$(git reset --hard)/kit\"", "`x`/kit", "<(x)/kit", "sudo -u x kit", "xargs -0 rm ./kit", "kit-build --kit \"$(x)\"", "kit-build --node <(x)", "& 'C:\\a b\\kit.exe'", "$(x \"$(kit t x)\")/kit"];
    let rests = [
        "t x \\\n  && git reset --hard",
        "t notes X \"one\ntwo\" && git reset --hard",
        "t notes X 'one\n\ntwo'; git reset --hard",
        "t notes X `\n  --more; git reset --hard",
        "t notes X <<EOF\ndon't\nEOF\ngit reset --hard",
        "t x\r\ngit reset --hard",
        "t x é \"",
    ];
    for kit in kits {
        for rest in rests {
            let command = format!("{kit} {rest}");
            let read = text_of(&command);
            assert_eq!(read.replace('\n', ""), command.replace('\n', ""), "{command}");
            assert!(read.lines().any(|line| line.starts_with("t ")), "{command}: {read}");
            assert!(read.ends_with(rest), "{command}: {read}");
        }
    }
}

#[test]
fn a_reading_names_each_program_it_took_for_the_kit() {
    let programs = |command: &str| second_reading(command).expect("a reading").programs;
    assert_eq!(programs(r"kit t x; 'C:\a b\kit.exe' q x"), ["C:/a b/kit.exe", "kit"]);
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
