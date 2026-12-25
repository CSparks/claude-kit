use super::*;

fn judged(command: &str, stub: bool, windows: bool) -> &'static str {
    python_stdin_command(command, &|_| stub, windows).map_or("", |f| f.reason.name())
}

const EMPTY_FALLBACK: &str = "python - <<'EOF' 2>/dev/null || node -e '\nconsole.log(1)\n'\nEOF";

#[test]
fn a_python_with_no_program_to_read_is_refused() {
    let hidden = ["echo \\\" ; python3 - ; echo \\\"", "echo $'a\\'' ; python3 - ; echo $'\\''"];
    for (command, why) in [
        (EMPTY_FALLBACK, "empty-heredoc"),
        ("python <<'EOF'\nEOF", "empty-heredoc"),
        ("python3 - <<EOF\n\nEOF", "empty-heredoc"),
        ("exec python - <<'EOF'\nEOF", "empty-heredoc"),
        ("py -0p && python - <<EOF\n\nEOF", "empty-heredoc"),
        ("python - <<EOF\n\nEOF\necho \\\"x\\\"", "empty-heredoc"),
        ("python - 2>/dev/null", "no-stdin"),
        ("python3 -", "no-stdin"),
        ("python", "no-stdin"),
        ("python3.14 - 2>&1", "no-stdin"),
        ("/c/Python314/python.exe -", "no-stdin"),
        ("C:\\Python314\\python.exe -", "no-stdin"),
        ("py -3", "no-stdin"),
        ("env PYTHONUTF8=1 python -", "no-stdin"),
        ("timeout 5 python3 -", "no-stdin"),
        ("cd x && command python3 -u -", "no-stdin"),
        ("py -0p; py -3", "no-stdin"),
        ("echo \\\"x\\\" && python3 -", "no-stdin"),
        (hidden[0], "no-stdin"),
        (hidden[1], "no-stdin"),
    ] {
        assert_eq!(judged(command, false, true), why, "{command:?}");
    }
}

#[test]
fn a_fed_python_a_script_and_a_listing_pass() {
    for command in [
        "python - <<'EOF'\nprint(1)\nEOF",
        "python3 <<EOF\nprint(1)\nEOF",
        "echo é; python3 <<EOF\nprint(1)\nEOF",
        "python3 script.py",
        "python x.py 2>/dev/null",
        "python -c \"print(1)\"",
        "python3 -m http.server",
        "cat f | python3 -",
        "echo 1 | python3",
        "python - < script.py",
        "python3 <<< \"print(1)\"",
        "python --version",
        "py -3 script.py",
        "node -e \"1\"",
        "echo python3 -",
        "ls | grep python",
        "cat > notes.md <<'EOF'\nrun: python -\nEOF",
        "py -0p",
        "py --list-paths",
        "py.exe -0p",
        "py -0p | head -3",
        "cd x && py -0p",
        "grep -E \"a\\\"float8\" notes.txt",
        "grep -E '^$' notes.txt",
        "python - <<'EOF'\nprint(\"a\\\"b\")\nEOF",
        "cat x | python3 - && echo \\\"done\\\"",
        "echo \\\" && python3 -c \"print(1)\"",
    ] {
        assert_eq!(judged(command, false, true), "", "{command:?}");
    }
}

#[test]
fn the_platform_and_the_store_stub_decide_the_rest() {
    assert_eq!(judged(EMPTY_FALLBACK, false, false), "");
    assert_eq!(judged("python3 - <<'EOF'\nprint(1)\nEOF", true, true), "store-stub");
    assert_eq!(judged("py -0p", true, true), "");
    assert!(is_stdin_python_command_line("python -"));
    assert!(!is_stdin_python_command_line("python x.py"));
    assert!(!is_stdin_python_command_line("python -mhttp.server"), "a module glued to its flag");
    assert!(is_stdin_python_command_line("\"C:\\Users\\A B\\python.exe\" -"), "a folder with a space");
    assert_eq!(judged("python -mhttp.server", false, true), "");
}

#[test]
fn the_stub_is_found_by_reading_path() {
    let temp = hook_core::testing::TempDir::new("python-stub");
    temp.write("Microsoft/WindowsApps/python.exe", "");
    temp.write("real/python3.exe", "");
    let mut env = Env::empty(true);
    let path = format!("{};{}", temp.path("real"), temp.path("Microsoft/WindowsApps"));
    env.set("PATH", &path);
    let cwd = temp.path("");
    assert!(is_store_python("python", &cwd, &env));
    assert!(!is_store_python("python3", &cwd, &env));
    assert!(!is_store_python("absent", &cwd, &env));
}
