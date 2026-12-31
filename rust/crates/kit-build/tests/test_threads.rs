mod support;

use support::Fixture;

#[test]
fn grant_bounds_libtest_but_preserves_custom_harness_arguments() {
    let at = Fixture::new("test-threads", 2);
    let cwd = at.game();
    at.write(
        "game/Cargo.toml",
        "[package]\nname='game'\nversion='0.1.0'\nedition='2021'\n[workspace]\n[[test]]\nname='custom'\nharness=false\n",
    );
    let report = r#"fn report() {
        println!("args: {}", std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    }"#;
    at.write("game/tests/ordinary.rs", &format!("#[test]\n{report}"));
    at.write("game/tests/custom.rs", &format!("{report}\nfn main() {{ report() }}"));
    for (name, flag, expected) in [
        ("custom", "--test-threads=32", "--test-threads=32"),
        ("ordinary", "--test-threads=32", "--test-threads=2"),
        ("ordinary", "--test-threads 32", "--test-threads 2"),
        ("ordinary", "--test-threads 1", "--test-threads 1"),
    ] {
        let out = at
            .rust(&cwd, &["test", "--test", name, "--", "--nocapture"])
            .args(flag.split_whitespace())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let notices = stderr.matches("test threads reduced from 32 to 2").count();
        assert_eq!(notices, usize::from(flag != expected), "{name}: {stderr}");
        assert!(
            out.status.success() && stdout.contains(&format!("args: --nocapture {expected}")),
            "{name}: {stdout} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
