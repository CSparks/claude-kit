use super::{unnested, unnested_lines, Stop};

#[test]
fn a_substitution_is_lifted_out_of_its_quotes_and_its_commands_follow() {
    for (line, lifted) in [
        (r#"echo "a $(b "c d") e" 2>&1 | wc"#, "echo \"a \"$(b \"c d\")\" e\" 2>&1  ; (b \"c d\"\n)| wc"),
        (
            r#"do echo "$(a "$(b "c")")"; done"#,
            "do echo \"\"$(a \"\"$(b \"c\")\"\" ; (b \"c\"\n))\"\" ; (a \"\"$(b \"c\")\"\" ; (b \"c\"\n)\n); done",
        ),
        ("for f in $(ls x); do y; done", "for f in $(ls x) ; (ls x\n); do y; done"),
        (r#"echo "${x} \" $(q ')"')""#, "echo \"${x} \\\" \"$(q ')\"')\"\" ; (q ')\"'\n)"),
        (r#"echo "$$(b)" 'it "$(is"'"#, r#"echo "$$(b)" 'it "$(is"'"#),
        ("grep -E 'a|b' x", "grep -E 'a|b' x"),
        (r#"echo "a `b "c"` d""#, "echo \"a \"$(b \"c\")\" d\" ; (b \"c\"\n)"),
        (r"echo `a \`b \$c\``", "echo $(a $(b $c) ; (b $c\n)) ; (a $(b $c) ; (b $c\n)\n)"),
        (r#"echo "`a \"b\"`""#, "echo \"\"$(a \"b\")\"\" ; (a \"b\"\n)"),
    ] {
        assert_eq!(unnested(line).as_deref(), Some(lifted), "{line}");
    }
}

#[test]
fn a_line_that_could_be_read_two_ways_gives_none() {
    let deep = format!("echo {}x{}", "\"$(echo ".repeat(9), ")\"".repeat(9));
    for line in [
        r#"echo "$(b "c")"#,
        r#"echo "$(b "c)""#,
        r#"echo "$(case x in x) echo ")";; esac)""#,
        "echo \"$(b # it's \")\"\n\")\"",
        "echo \"$(cat <<E\n)\"\nE\n)\"",
        r#"echo "$(b `c "d")""#,
        r#"echo `b "c`"#,
        r#"echo "$(b $'\'' "c")""#,
        r#"echo "${x:-"$(b)"}""#,
        r#"echo "a") "$(b "c")""#,
        &deep,
    ] {
        assert_eq!(unnested(line), None, "{line}");
    }
}

#[track_caller]
fn whole(text: &str, lines: &str) {
    let found = unnested_lines(text);
    assert_eq!((found.text.as_str(), found.stopped), (lines, Ok(())), "{text}");
}

#[test]
fn comments_strings_and_case_statements_are_read() {
    for (text, lines) in [
        ("a # it's \\\nb", "a \nb"),
        ("a \"$(b # c\nd)\"", "a \"\"$(b \nd)\"\" ; (b \nd\n)"),
        (r"a $'it\'s\n' $'b' && c", "a 'it'\"'\"'s\n' 'b' && c"),
        (r#"a $"b $(c "d")" e"#, "a \"b \"$(c \"d\")\"\" e ; (c \"d\"\n)"),
        (r"a '$' b\$'c'", r"a '$' b\$'c'"),
        (
            "if a; then case $x in (b|'c)') d \"$(e)\" ;; *) cd f && g;& h) esac; i | wc",
            "if a; then { : $x ; d \"\"$(e)\"\"  ; (e\n) ; cd f && g ;  ; }; i | wc",
        ),
        ("a \"$(case b in c) d \"e\";; esac)\"", "a \"\"$({ : b ; d \"e\" ; })\"\" ; ({ : b ; d \"e\" ; }\n)"),
        ("a\ncase b in\n  c) d # e\n  ;;\nesac\nf", "a\n{ : b ; d \n   ; }\nf"),
        ("case b in c) echo esac;; d) e;; esac", "{ : b ; echo esac ; e ; }"),
        ("echo case b $'\\''", "echo case b ''\"'\"''"),
        ("case b in c) echo $(d) esac;; e) f;; esac", "{ : b ; echo $(d) esac ; (d\n) ; f ; }"),
        ("git reset --hard \\", "git reset --hard "),
    ] {
        whole(text, lines);
    }
}

#[test]
fn a_case_statement_is_read_wherever_a_command_starts_and_nowhere_else() {
    for (text, lines) in [
        ("case b in c) (d) esac; e", "{ : b ; (d)  ; }; e"),
        ("case b in c) { d; } esac; e", "{ : b ; { d; }  ; }; e"),
        ("case b in c) if d; then e; fi esac; f", "{ : b ; if d; then e; fi  ; }; f"),
        ("case b in c) for d in e; do f; done esac; g", "{ : b ; for d in e; do f; done  ; }; g"),
        ("case b in c) case d in e) f;; esac esac; g", "{ : b ; { : d ; f ; }  ; }; g"),
        ("if case b in c) d;; esac; then e; fi", "if { : b ; d ; }; then e; fi"),
        ("while ! case b in c) d;; esac; do e; done", "while ! { : b ; d ; }; do e; done"),
        ("until time -p case b in c) d;; esac; do e; done", "until time -p { : b ; d ; }; do e; done"),
        ("f() case b in c) d;; esac; e", "f() { : b ; d ; }; e"),
        ("function f { case b in c) d;; esac; }", "function f { { : b ; d ; }; }"),
        ("a &&\\\ncase b in c) d;; esac", "a &&\\\n{ : b ; d ; }"),
        ("for case in esac; do if b; then c; fi; done", "for case in esac; do if b; then c; fi; done"),
        ("echo then case b; a=(case b); [[ a && case == b ]]", "echo then case b; a=(case b); [[ a && case == b ]]"),
    ] {
        whole(text, lines);
    }
}

#[test]
fn the_text_of_a_heredoc_is_left_out_and_the_commands_in_it_are_kept() {
    for (text, lines) in [
        ("a <<E\nit's\nE\nb", "a \nb"),
        ("a <<-'E' | c\n\t$(d)\n\tE\nb", "a  | c\nb"),
        ("a <<E\n$(b \"c\") \\$(d) ${x:-`e`}\nE", "a  ; (b \"c\"\n) ; (e\n)"),
        ("a <<E <<\"F\"\nx\nE\ny\nF\nb", "a  \nb"),
        ("a -m \"$(cat <<'E'\nit's \"b\nE\n)\" && c", "a -m \"\"$(cat \n)\"\"  ; (cat \n\n)&& c"),
        ("case b in c) d <<E ;;\nit's\nE\ne) f;; esac", "{ : b ; d   ; f ; }"),
        ("a $((1<<2)) \"$((b<<c))\"; ((d<<=1)); e <<<f", "a $((1<<2)) \"$((b<<c))\"; ((d<<=1)); e <<<f"),
    ] {
        whole(text, lines);
    }
}

#[test]
fn the_text_a_parameter_may_give_stands_in_its_place() {
    for (text, lines) in [
        ("${x:-git reset} ${y:+--hard}", "git reset --hard"),
        ("a ${x:-'b c'}\"${y-it's \"d\"}\" ${z:-}", "a 'b c'\"it's d\" ${z:-}"),
        ("a \"${x:-$(b \"c\")}\"", "a \"\"$(b \"c\")\"\" ; (b \"c\"\n)"),
        ("a \"${x%\"$(b)\"}\" ${y//\\'/} ${z[1]#'}'}", "a \"${x}\" ${y} ${z[1]} ; (b\n)"),
        ("a ${x:-b;c}", "a b\\;c"),
        ("a ${#x} ${!x} ${x[@]} ${@:2} ${#} ${x:1}", "a ${#x} ${!x} ${x[@]} ${@:2} ${#} ${x:1}"),
    ] {
        whole(text, lines);
    }
}

/// One text for each place the reader stops at, and the line above it still read.
#[test]
fn every_early_end_names_its_reason() {
    let (groups, backticks) = ("(".repeat(6), format!("a {}`b`{}", "$(".repeat(5), ")".repeat(5)));
    let parameters = format!("a {}", "${x:-".repeat(6));
    let cases = "case a in b) ".repeat(6);
    let torn = [
        "a 'b", "a \"b", "a \"b\\", "a $(b", "a `b", "a `b\\", "(a", "a ${b", "a ${b:-c", "a \"${b:-c", "a $'b", "case b", "case b in",
        "case b in c", "case b in 'c", "case b in c\\", "case b in c) d", "a <<'E",
    ];
    let forms = [
        "case b in $(c)) d;; esac", "case b in @(c|d)) e;; esac", "case b in \"$c\") d;; esac", "case b in ${c:-)}) d;; esac",
        "case b in c\\\n) d;; esac", "case b c", "case (b) in c) d;; esac", "case; a", "for case in esac; do case; done",
        "coproc a { b; }", "a; esac", "a) b", "ca\\\nse b in c) d;; esac", "case b in c) d;; es\\\nac; e",
    ];
    let heredocs = [
        "a <<E\nb", "a <<$E\nb\n$E", "a << ;", "a <<'E\\'\nb", "a <<\\", "a $(b <<E)\nE", "a <<E $(b\nc\nE\n)", "a <<E\n$(b\nE\nc",
        "case a in b) c <<E;; d) e\nE\n;; esac",
    ];
    for (stop, texts) in [
        (Stop::Torn, &torn[..]),
        (Stop::Deep, &[&groups, &backticks, &parameters, &cases]),
        (Stop::Spelling, &[r"a $'\x{72}'", r"a `b $'\x{72}'`"]),
        (Stop::Form, &forms),
        (Stop::Expansion, &["a ${b:-$'c'}", "a \"${b%'}'}\"", "a \"${b%'c}\"", "a ${b[\"c\"]}", "a ${%\"b\"}"]),
        (Stop::Heredoc, &heredocs),
        (Stop::Comment, &["a $(b # it's\n)"]),
        (Stop::Backticks, &["a `b \"c`; d", "a `(b`; c"]),
    ] {
        for text in texts {
            let found = unnested_lines(&format!("z\n{text}"));
            assert_eq!((found.stopped, found.text.as_str()), (Err(stop), "z"), "{text}");
        }
    }
}
