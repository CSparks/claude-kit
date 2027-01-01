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

/// The text written, its blanks as one and none at its ends.
#[track_caller]
fn whole(text: &str, lines: &str) {
    let found = unnested_lines(text);
    let plain = |text: &str| text.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    assert_eq!((plain(&found.text), found.stopped), (plain(lines), Ok(())), "{text}");
}

#[test]
fn comments_strings_and_case_statements_are_read() {
    for (text, lines) in [
        ("a # it's \\\nb", "a \nb"),
        ("a \"$(b # c\nd)\"", "(b \nd\n) && a \"\"$(b \nd)\"\""),
        (r"a $'it\'s\n' $'b' && c", "a 'it'\"'\"'s\n' 'b' && c"),
        (r#"a $"b $(c "d")" e"#, "(c \"d\"\n) && a \"b \"$(c \"d\")\"\" e"),
        (r"a '$' b\$'c'", r"a '$' b\$'c'"),
        (
            "if a; then case $x in (b|'c)') d \"$(e)\" ;; *) cd f && g;& h) esac; i | wc",
            "if a; then { : $x ; (e\n) && d \"\"$(e)\"\" ; cd f && g ; ; }; i | wc",
        ),
        ("a \"$(case b in c) d \"e\";; esac)\"", "({ : b ; d \"e\" ; }\n) && a \"\"$({ : b ; d \"e\" ; })\"\""),
        ("a\ncase b in\n  c) d # e\n  ;;\nesac\nf", "a\n{ : b ; d \n ; }\nf"),
        ("case b in c) echo esac;; d) e;; esac", "{ : b ; echo esac ; e ; }"),
        ("echo case b $'\\''", "echo case b ''\"'\"''"),
        ("case b in c) echo $(d) esac;; e) f;; esac", "{ : b ; (d\n) && echo $(d) esac ; f ; }"),
        ("git reset --hard \\", "git reset --hard "),
        ("a\\\nb \"c\\\nd\" && \\\ne", "ab \"cd\" && e"),
        ("(a)#'\nb >#'\nc", "(a)\nb >\nc"),
        ("a \"b\\`c\"", "a \"b\"'`'\"c\""),
    ] {
        whole(text, lines);
    }
}

#[test]
fn a_case_statement_is_read_wherever_a_command_starts_and_nowhere_else() {
    for (text, lines) in [
        ("case b in c) (d) esac; e", "{ : b ; (d) ; }; e"),
        ("case b in c) { d; } esac; e", "{ : b ; { d; } ; }; e"),
        ("case b in c) if d; then e; fi esac; f", "{ : b ; if d; then e; fi ; }; f"),
        ("case b in c) for d in e; do f; done esac; g", "{ : b ; for d in e; do f; done ; }; g"),
        ("case b in c) case d in e) f;; esac esac; g", "{ : b ; { : d ; f ; } ; }; g"),
        ("if case b in c) d;; esac; then e; fi", "if { : b ; d ; }; then e; fi"),
        ("while ! case b in c) d;; esac; do e; done", "while ! { : b ; d ; }; do e; done"),
        ("until time -p case b in c) d;; esac; do e; done", "until time -p { : b ; d ; }; do e; done"),
        ("f() case b in c) d;; esac; e", "f() { : b ; d ; }; e"),
        ("function f { case b in c) d;; esac; }", "function f { { : b ; d ; }; }"),
        ("a &&\\\ncase b in c) d;; esac", "a &&{ : b ; d ; }"),
        ("for case in esac; do if b; then c; fi; done", "for case in esac; do if b; then c; fi; done"),
        ("echo then case b; a=(case b); [[ a && case == b ]]", "echo then case b; a=(case b); [[ a && case == b ]]"),
        (">a case b", ">a case b"),
    ] {
        whole(text, lines);
    }
}

#[test]
fn the_text_of_a_heredoc_is_left_out_and_the_commands_in_it_are_kept() {
    for (text, lines) in [
        ("a <<E\nit's\nE\nb", "a \nb"),
        ("a <<-'E' | c\n\t$(d)\n\tE\nb", "a | c\nb"),
        ("a <<E\n$(b \"c\") \\$(d) ${x:-`e`}\nE", "(b \"c\"\n) && (e\n) && a"),
        ("a <<E <<\"F\"\nx\nE\ny\nF\nb", "a \nb"),
        ("a -m \"$(cat <<'E'\nit's \"b\nE\n)\" && c", "(cat \n\n) && a -m \"\"$(cat \n)\"\" && c"),
        ("case b in c) d <<E ;;\nit's\nE\ne) f;; esac", "{ : b ; d ; f ; }"),
        ("a $((1<<2)) \"$((b<<c))\"; ((d<<=1)); e <<<f", "a $((1<<2)) \"$((b<<c))\"; ((d<<=1)); e <<<f"),
    ] {
        whole(text, lines);
    }
}

#[test]
fn the_text_a_parameter_may_give_stands_in_its_place_or_is_left_out() {
    for (text, lines, without) in [
        ("${x:-git reset} --hard", "git reset --hard", Some(" --hard")),
        ("a ${x:-'b c'}\"${y-it's \"d\"}\" ${z:-}", "a 'b c'\"it's d\" ${z:-}", Some("a \"${y}\" ${z:-}")),
        ("a \"${x:-$(b \"c\")}\"", "(b \"c\"\n) && a \"\"$(b \"c\")\"\"", Some("(b \"c\"\n) && a \"${x}\"")),
        ("a \"${x%\"$(b)\"}\" ${y//\\'/} ${z[1]#'}'}", "(b\n) && a \"${x}\" ${y} ${z[1]}", None),
        ("a ${x:-b;c}", "a b\\;c", Some("a ")),
        ("a ${#x} ${!x} ${x[@]} ${@:2} ${#} ${x:1}", "a ${#x} ${!x} ${x[@]} ${@:2} ${#} ${x:1}", None),
        ("$x ${y} $1 a $z; then $x b", "$x ${y} $1 a $z; then $x b", Some(" a $z; then b")),
        ("a $(( $(b) + ${c} ))", "(b\n) && a $(( $(b) + ${c} ))", None),
        ("${x+a} ${y:-} b", "a ${y:-} b", Some("b")),
        ("if>&2 $x a $y; then b; fi", "if>&2 $x a $y; then b; fi", Some("if>&2 a $y; then b; fi")),
        ("> f c=1 $x a $y", "> f c=1 $x a $y", Some("> f c=1 a $y")),
        ("${x%\"b\"} a $y", "${x} a $y", Some("a $y")),
    ] {
        whole(text, lines);
        let plain = |text: &str| text.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
        assert_eq!(unnested_lines(text).without_texts.as_deref().map(plain), without.map(plain), "{text}");
    }
    assert_eq!(unnested_lines("${x:-a} ${y:-b} c").stopped, Err(Stop::Expansion), "each may stand there or not");
}

#[test]
fn a_list_in_braces_is_written_as_the_words_it_makes() {
    for (text, lines) in [
        ("a b/{c,d}.e f", "a b/c.e b/d.e f"),
        ("a --{b,c}{d,}>f; g", "a --bd --b --cd --c>f; g"),
        ("for a in {08..10} {2..1}; do b; done", "for a in 08 09 10 2 1; do b; done"),
        ("a {} -b{} {b,c}{}", "a {} -b{} b{} c{}"),
        ("a $b/{c,d}.e $b{c,d}", "a $b/c.e $b/d.e $bc $bd"),
        ("a b@{$c} \"$d\"", "a b@{$c} \"$d\""),
        ("a b@{$c,d}", "a b@$c b@d"),
        ("a \"$b\"/{c,d}.e; f", "a \"$b\"/c.e \"$b\"/d.e; f"),
        ("a \"/b c/$d/\"{e,f} g", "a \"/b c/$d/\"e \"/b c/$d/\"f g"),
        ("a 'b {c,d}'{\"e,f\",g}'h'", "a 'b {c,d}'\"e,f\"'h' 'b {c,d}'g'h'"),
        ("a \"{b,c}\" \"$d\"", "a \"{b,c}\" \"$d\""),
    ] {
        whole(text, lines);
    }
    for text in ["a=1 {b,c}", "a \"${b}\"/{c,d}", "a \"$(b)\"{c,d}", "a \"b\\\"\"{c,d}", "a \"1\"{\"1\"..3}", "a \u{e000}{b,c}", "a {b,{c,d}}", "a {1..900}", "a {b,c}\\\nd", "a=({b,c})", "a {b..c}", "a ${b}{c,d}", "a $1{c,d}", "a b@{$c$1,d}", "a {b,c"] {
        assert_eq!(unnested_lines(text).stopped, Err(Stop::Words), "{text}");
    }
}

/// One text for each place the reader stops at, and the line above it still read.
#[test]
fn every_early_end_names_its_reason() {
    let (groups, backticks) = ("( ".repeat(6), format!("a {}`b`{}", "$(".repeat(5), ")".repeat(5)));
    let parameters = format!("a {}", "${x:-".repeat(6));
    let cases = "case a in b) ".repeat(6);
    let torn = [
        "a 'b", "a \"b", "a \"b\\", "a $(b", "a `b", "a `b\\", "(a", "a ${b", "a ${b:-c", "a \"${b:-c", "a $'b", "case b", "case b in",
        "case b in c", "case b in 'c", "case b in c\\", "case b in c) d", "a <<'E", "a $((b", "a $(( $(b) ",
    ];
    let forms = [
        "case b in $(c)) d;; esac", "case b in @(c|d)) e;; esac", "case b in \"$c\") d;; esac", "case b in ${c:-)}) d;; esac",
        "case b in c\\\n) d;; esac", "case b c", "case (b) in c) d;; esac", "case; a", "for case in esac; do case; done", "case b\\\n in c) d;; esac",
        "coproc a { b; }", "a; esac", "a) b", "ca\\\nse b in c) d;; esac", "case b in c) d;; es\\\nac; e", "a $\\\n(b)", "a <\\\n<E", "a b(c)", "a $x(b)",
        "((a); b)", "((a;b))", "a $[1]", "a \"$[1]\"", "a $(( $(b) ) )", "a $(( $(b) + 'c' ))",
        "a \"$\\\n(b)\"", "a <<E\n$\\\n(b)\nE", "a ${b:-$\\\n(c)}",
    ];
    let heredocs = [
        "a <<E\nb", "a <<$E\nb\n$E", "a << ;", "a <<'E\\'\nb", "a <<\\", "a $(b <<E)\nE", "a <<E $(b\nc\nE\n)", "a <<E\n$(b\nE\nc",
        "case a in b) c <<E;; d) e\nE\n;; esac", "a <<E\u{a0}\nb\nE\u{a0}", "a <<E\r\nb\nE\r", "a <<E\nb\\\nE\nE", "a <<E; cd b\n$(c)\nE",
    ];
    for (stop, texts) in [
        (Stop::Torn, &torn[..]),
        (Stop::Deep, &[&groups, &backticks, &parameters, &cases]),
        (Stop::Character, &["a\u{a0}#'", "a \r", "a\u{b}b", "case b\u{a0}in c) d;; esac", "case b in c\r) d;; esac", "a \"$\r(b)\"", "a $'b\\\r'", "a \\\r\nb"]),
        (Stop::Spelling, &[r"a $'\x{72}'", r"a `b $'\x{72}'`"]),
        (Stop::Form, &forms),
        (Stop::Words, &["{a,b}", "a {b..c}", "a? b", "/c/[d] e"]),
        (
            Stop::Expansion,
            &["a ${b:-$'c'}", "a \"${b%'}'}\"", "a \"${b%'c}\"", "a ${b[\"c\"]}", "a ${%\"b\"}", "${ a; }", "${| a; }", "a ${b c}", "a ${}", "a $(( $(b) + ${c ))"],
        ),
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
