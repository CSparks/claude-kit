use super::only_reads;

const HOME: &str = "C:\\Users\\U s";
const PREFIX: &str = "export CLAUDE_KIT_BUILD_WRITER='a1-b|c2'; export PATH=\"/c/Users/U s/.claude/claude-kit-runtime/9a58/bin/build-shims:$PATH\";";

fn bash(line: &str) -> bool {
    only_reads(line, false, "D:/kit", HOME)
}

#[test]
fn every_listed_form_is_proven() {
    for line in [
        "cat -n a.rs b.rs",
        "head -n 5 a && head -40 a; head -c200 a",
        "tail -n +3 a || tail -5 a",
        "wc -l a | sort -rn -k 1 | uniq -c | cut -d ' ' -f 2",
        "ls -la --time-style=full-iso src/*.rs; pwd; true",
        "echo \"== $\" '-n'; printf '%s\\n' x",
        "grep -rnE 'a|b' src --include='*.rs' | head",
        "git diff -U5 -uno; git status -uno; git diff -U",
        "grep -n -A2 -e \"a \\\" b\" -- a.rs 2>/dev/null",
        "rg -n --glob='*.rs' 'fn ' src 2>&1 | tail -3",
        "sed -n '1,20p' a; sed -n '/^fn/,$p;3p' a",
        "find src crates -maxdepth 2 -name '*.rs' -not -path '*/t/*' -type f -print >/dev/null",
        "git -C /d/dev/x --no-pager log --oneline -5 -- src",
        "git show --stat --format=%h HEAD; git diff --cached --name-only; git status --short",
        "git rev-parse --short HEAD; git ls-files --others --exclude-standard; git blame -L 1,4 a; git branch --show-current",
        "D=/d/dev/x; cat \"$D/a\" && tail -n 2 ${D}/b",
        "builds --result run-1; builds --log x --since 2h --failed",
        "cat a;",
    ] {
        assert!(bash(line), "{line}");
    }
    for build in [
        "cargo build -p x --release",
        "cargo check --all-targets --offline -j 4 2>&1 | tail -5",
        "cargo test -p x --test y -- --nocapture | grep FAIL",
        "cargo clippy --manifest-path rust/Cargo.toml -- -D warnings",
    ] {
        let line = format!("{PREFIX} {build}");
        assert!(bash(&line), "{line}");
    }
    for line in [
        "Get-Content -Path D:\\dev\\a.rs -TotalCount 5",
        "Get-ChildItem src -Recurse -Filter *.rs | Select-Object -First 3 -Property Name,Length",
        "Select-String -Pattern 'fn ' -Path src\\*.rs | Measure-Object -Line 2>$null",
        "git -C D:/dev/x status --short; git log --oneline -3",
    ] {
        assert!(only_reads(line, true, "D:/kit", HOME), "{line}");
    }
}

#[test]
fn nothing_else_is_proven() {
    for line in [
        "",
        // The shapes the review of 75600e88 found.
        "cat <<EOF\nx",
        "cat a >&out.rs",
        "find . -flsfile",
        "find . -fprint0 out",
        "sort --outp=a.rs a",
        "curl -so a.rs http://x",
        "awk '{print > \"out\"}' a",
        "git -c diff.tool=x diff",
        "git --exec-path=/tmp log",
        "git --config-env=core.pager=X log",
        "timeout 5 rm a",
        "nohup cat a",
        "sudo cat a",
        "docker run x",
        "make",
        "./target/debug/x",
        // Writes and what cannot be told.
        "sed -i s/a/b/ a",
        "sed -n 'w out' a",
        "sed -n '1p;w out' a",
        "sed -n '/[/]p;w x' a",
        "sed -n 1p -i a",
        "cat a > out.txt",
        "cat a > target/t.log",
        "cat a >> /dev/null2",
        "cat a 1>x",
        "cat a &> x",
        "cat a | tee out.log",
        "find . -delete",
        "find . -exec rm {} +",
        "find . | xargs rm",
        "cat \"$(rm a)\"",
        "cat `rm a`",
        "cat <(rm a)",
        "echo $((1+1))",
        "cp a b",
        "sort -o a a",
        "sort -T . a",
        "uniq a b",
        "tail -f a",
        "rg --pre ./x.sh fn",
        "rg -z fn",
        "printf -v PATH x",
        "trap 'rm a' EXIT",
        "git log --output=x",
        "git diff -U --output=x",
        "head -n --outp a",
        "false && T=a; cat \"$T\"",
        "printf '%n' PATH",
        "grep a src --include=*.rs",
        "ls *.rs",
        "git diff --ext-diff",
        "git show --textconv",
        "git branch x",
        "git branch -D x",
        "git push",
        "git fetch",
        "git config a b",
        "git -C //host/share log",
        "git -C $X log",
        "grep -f//host/share/p a",
        "grep --include=//host/share a",
        "cat //host/share/a",
        "cat '\\\\host\\share\\a'",
        "PATH=/x; cat a",
        "GIT_EXTERNAL_DIFF=rm; git diff",
        "GIT_PAGER=rm git log",
        "T=x cat a",
        "T=-o; sort $T a",
        "T='a b'; cat $T",
        "false || T=a; cat \"$T\"",
        "ls *",
        "find . -name -*",
        "cat $HOME/a",
        "export A=1; cat a",
        "cargo test",
        "export PATH=\"/tmp/bin/build-shims:$PATH\"; cargo test",
        "for f in a; do cat $f; done",
        "f() { rm a; }; f",
        "{ cat a; }",
        "(cat a)",
        "cat a\nrm b",
        "cat a & rm b",
        "cat a |",
        "cat 'a",
        "cat a # x",
        "git log --grep $'x'",
        "node x.js; cat a",
        "python -c 1",
        "env cat a",
        "/bin/cat a",
    ] {
        assert!(!bash(line), "{line}");
    }
    for build in ["cargo build --target-dir src", "cargo build -p --config", "cargo fmt","cargo clippy --fix", "cargo +nightly test", "cargo run", "cargo test --config x", "timeout 5 cargo test", "builds --run ls"] {
        let line = format!("{PREFIX} {build}");
        assert!(!bash(&line), "{line}");
    }
    for line in [
        "Get-Content a | ForEach-Object { Remove-Item $_ }",
        "(gi a.rs).Delete()",
        "Get-Content a; & $x",
        "Get-Content a | Set-Content b",
        "Get-Content a -Wait",
        "Get-Content a > b",
        "Get-Content \\\\host\\share\\a",
        "Get-Content $env:TEMP\\a",
        "Get-Content a; [IO.File]::Delete('a')",
        "Get-Content a; Remove-Item a",
        "gc a",
        "Select-Object -Property @{n='x';e={rm a}}",
        "git log \u{2013}-output=x",
    ] {
        assert!(!only_reads(line, true, "D:/kit", HOME), "{line}");
    }
}
