//! The one wording of a `builds --run` call's form, shared by the gate's refusal and the launcher's usage error. The
//! text `builds --help` prints stays in JavaScript with the command-line tool.

/// A run's kill limit in seconds.
pub const RUN_LIMIT_DEFAULT_S: u32 = 1200;
/// The most an override that names its reason (`--limit N --why "<reason>"`) may ask.
pub const RUN_LIMIT_MAX_S: u32 = 7200;
pub const LAUNCHER_USAGE: &str = "builds --run \"<command>\" --out <file> --timeout N --tool-timeout N";
pub const LAUNCHER_EXAMPLE: &str = "builds --run \"cd crates/foo && cargo test -p foo 2>&1 | tail -30\" --out crates/foo/target/test.txt --timeout 170 --tool-timeout 180";

/// The wrong turns agents make, one line each.
pub fn launcher_notes() -> [String; 3] {
    [
        "--out is target/<file> relative to the directory you run in, or a file under the session scratchpad.".to_string(),
        "A cd, a pipe and a redirect go INSIDE the quoted command; nothing follows the call. When it ends, read the --out file."
            .to_string(),
        format!(
            "A run is stopped after {RUN_LIMIT_DEFAULT_S} s. A run known to be longer (a full suite the maintainer approved) adds --limit N --why \"<reason>\", N at most {RUN_LIMIT_MAX_S}; the reason is recorded on the run, in finished.log and in builds --result."
        ),
    ]
}
