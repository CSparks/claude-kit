use super::only_reads;

const HOME: &str = "C:\\Users\\U s";
const PREFIX: &str = "export CLAUDE_KIT_BUILD_WRITER='a1-b|c2'; export PATH=\"/c/Users/U s/.claude/claude-kit-runtime/9a58/bin/build-shims:$PATH\";";

fn proven(line: &str) -> bool {
    only_reads(line, "D:/kit", HOME)
}

#[test]
fn every_listed_form_is_proven() {
    for line in [
        "cat -n a.rs b.rs",
        "head -n 5 a && head -40 a; head -c200 a",
        "tail -n +3 a || tail -5 a",
        "wc -l a | sort -rn -k 1 | cut -d ' ' -f 2",
        "ls -la --time-style=full-iso src/*.rs; pwd; true",
        "cat src/a?.rs; head -n 1 src/*; wc -l src/*.rs; grep -n fn src/*.rs; rg fn src/[ab]",
        "echo \"== x\" '-n'; printf '%s\\n' x",
        "grep -rnE 'a|b' src --include='*.rs' | head",
        "grep -n -A2 -e \"a \\\" b\" -- a.rs 2>/dev/null",
        "rg -n --glob='*.rs' 'fn ' src 2>&1 | tail -3 >/dev/null",
        "sed -n '1,20p' a; sed -n '/^fn/p;3p' a",
        "find src crates -maxdepth 2 -name '*.rs' -not -path '*/t/*' -type f -print",
        "git -C /d/dev/x --no-pager log --oneline -5 -- src",
        "git show --stat --format=%h HEAD; git diff --cached --name-only; git status --short",
        "git diff -U5 -uno; git status -uno; git diff -U",
        "git rev-parse --short HEAD; git ls-files --others --exclude-standard; git blame -L 1,4 a; git branch --show-current",
        "builds; builds --log; builds --log x --since 2h --failed",
        "cat a;",
        "cd /d/dev/x && cat a; cd 'C:\\dev\\my kit' && ls -la",
        "cd rust/crates\ncat a; cd ..\n\nhead -n 2 b 2>/dev/null\ncat c",
        "cat a;\nls",
        "q code 'fn x' --path src -i -C 2 --limit 0 | head -5; q sym Foo --type struct,impl; q file '*.rs'",
        "q fts read only --any --limit 5; q show KIT-D239 KIT-T2506; q open all --status todo; q recent 7d",
        "q trail a-1; q governing src/x.rs; q doc-trail a-1; q lines src/x.rs --range 1-20; q code -- -x",
        "q gates agent; q gates question --check-text 'Should it run?'",
        "grep -rn fn src --include=*.rs --exclude=*.md",
    ] {
        assert!(proven(line), "{line}");
    }
    for build in [
        "cargo build -p x --release",
        "cargo check --all-targets --offline -j 4 2>&1 | tail -5",
        "cargo test -p x --test y -- --nocapture | grep FAIL",
        "cargo clippy --manifest-path rust/Cargo.toml -- -D warnings",
    ] {
        let line = format!("{PREFIX} {build}");
        assert!(proven(&line), "{line}");
    }
}

#[test]
fn nothing_else_is_proven() {
    for line in [
        "",
        // No variable and no backtick, quoted or not.
        "D=/d/x; cat \"$D/a\"",
        "echo '$x'",
        "grep 'a$' f",
        "sed -n '1,$p' a",
        "echo '`'",
        "cat \"$(rm a)\"",
        "cat $HOME/a",
        // `uniq`, and globs anywhere but the operands of the commands that take them.
        "uniq a",
        "sort a*",
        "git log src*",
        "find src*",
        "echo a*",
        "sed -n 1p a*",
        "head -n a* f",
        "grep -e a* f",
        "ls *.rs",
        "find . -name -*",
        // Redirects other than the three tokens.
        "cat a 2> /dev/null",
        "cat a > /dev/null",
        "cat a \"2\">&1",
        "cat a 2>&\"1\"",
        "cat a >/dev/null''",
        "cat a >'/dev/null'",
        "cat a 1>/dev/null",
        "cat a >&2",
        "cat a >&out.rs",
        "cat a &> x",
        "cat a > out.txt",
        "cat a >> /dev/null",
        // `builds` beyond its log.
        "builds --run ls",
        "builds --log --run=ls",
        "builds --wait x",
        "builds --result x",
        "builds x",
        "builds --since 2h",
        "builds --log x --since -2h",
        "echo --run",
        // Two slashes or two backslashes anywhere.
        "grep '//' a",
        "cat a//b",
        "cat '\\\\host\\share'",
        "cat '/''/host/a'",
        "grep -f//host/share/p a",
        "git log --format=%s//x",
        // An option value that starts with `-`.
        "head -n -5 a",
        "head -n-5 a",
        "cut -d- -f1 a",
        "grep -e -x a",
        "grep --include=-x a src",
        "find . -mtime -1",
        "git -C -x log",
        "git diff -U --output=x",
        // Writes and what cannot be told.
        "cat <<EOF\nx",
        "sed -i s/a/b/ a",
        "sed -n 'w out' a",
        "sed -n '1p;w out' a",
        "sed -n '/[/]p;w x' a",
        "sed -n 1p -i a",
        "find . -flsfile",
        "find . -fprint0 out",
        "find . -delete",
        "find . -exec rm {} +",
        "find . | xargs rm",
        "sort --outp=a.rs a",
        "sort -o a a",
        "cat a | tee out.log",
        "curl -so a.rs http:x",
        "awk '{print > \"out\"}' a",
        "git -c diff.tool=x diff",
        "git --exec-path=/tmp log",
        "git --config-env=core.pager=X log",
        "git log --output=x",
        "git diff --ext-diff",
        "git show --textconv",
        "git branch x",
        "git push",
        "git config a b",
        "tail -f a",
        "rg --pre ./x.sh fn",
        "rg -z fn",
        "printf -v PATH x",
        "printf '%n' PATH",
        "PATH=/x; cat a",
        "GIT_PAGER=rm git log",
        "timeout 5 rm a",
        "nohup cat a",
        "env cat a",
        "/bin/cat a",
        "make",
        "cargo test",
        "export A=1; cat a",
        "(cat a)",
        "{ cat a; }",
        "cat a\nrm b",
        "cat a &&\nls",
        "cat a |\nhead",
        "cat a \\\n b",
        "cat a\r\nls",
        // A newline anywhere but between two commands, quoted or escaped.
        "rg fn src \"\\\n--pre=./x.sh\"",
        "git diff \"\\\n--output=x\"",
        "find . \"\\\n-delete\"",
        "grep 'a\nb' f",
        "echo \"a\nb\"",
        "echo 'a\rb'",
        "cat a & rm b",
        // `cd` with a write behind it, or in any other form.
        "cd x && rm y",
        "cd x; rm y",
        "cd x\nrm y",
        "cd \"$X\"",
        "cd -",
        "cd -P x",
        "cd",
        "cd a b",
        "cd ~",
        "cd ~/x",
        "cd x*",
        "cd //host/share",
        "cd '\\\\host\\share'",
        "cd x || cat a",
        "cat a | cd x",
        "cd x | cat a",
        // `q` beyond its reading verbs and their options.
        "q sql 'select 1'",
        "q verify",
        "q topics",
        "q gates question --draft f.json",
        "q gates reply --draft=f.txt",
        "q code x --rev HEAD",
        "q code x --bogus",
        "q code x -C2",
        "q fts x --path y",
        "q show a --draft",
        "q lines a --range -20",
        "q open --limit=3",
        "q --root x code y",
        "q nope",
        "q code x; q cap bug y",
        "cap bug x",
        "t new bug x",
        "q code x && t status a done",
        "q code *",
        // Only the two grep options may be an unquoted glob.
        "grep a src --include=*.r*",
        "grep a src --include=*",
        "grep a src --glob=*.rs",
        "ls --include=*.rs",
        "sort --exclude=*.rs",
        "grep -e --include=*.rs a",
        "cat a |",
        "cat 'a",
        "cat a # x",
        "cat <(rm a)",
        "node x.js; cat a",
        "Get-Content a",
    ] {
        assert!(!proven(line), "{line}");
    }
    for build in ["cargo build --target-dir src", "cargo build -p --config", "cargo fmt", "cargo clippy --fix", "cargo +nightly test", "cargo run", "cargo test --config x", "timeout 5 cargo test"] {
        let line = format!("{PREFIX} {build}");
        assert!(!proven(&line), "{line}");
    }
    for prefix in [
        "export CLAUDE_KIT_BUILD_WRITER='a b'; export PATH=\"D:/kit/bin/build-shims:$PATH\";",
        "export CLAUDE_KIT_BUILD_WRITER='a'; export PATH=\"/tmp/bin/build-shims:$PATH\";",
        "export  CLAUDE_KIT_BUILD_WRITER='a'; export PATH=\"D:/kit/bin/build-shims:$PATH\";",
    ] {
        let line = format!("{prefix} cargo test");
        assert!(!proven(&line), "{line}");
    }
}
