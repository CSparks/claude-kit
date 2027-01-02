# Builds and tests
before: A build or a test

## test-touched
- **Automated tests are Claude's, end to end (KIT-D045).** Run them and act on the
  results. Never hand the maintainer a test command as the receipt — they do UAT
  only. Cite results as already-run evidence ("116 passed", the sha), never as
  instructions. **One tests rule (RDG-D065; KIT-D195):** the tests covering what a change touched
  run before that change is committed: a targeted test (one named test or test file aimed at the
  change or fault in hand) runs without asking, output to a file. A whole suite (every test of a
  crate, a batch across crates, the workspace, the demo's full set) never runs at a commit or a push
  and is never run without his approval; full suites are for a dire situation only, and none is
  scheduled (KIT-D209). His words: "The policy should be anything that was touched gets tested before commits. NOt
  full suite." and "TARGETED TESTS are allowed. RUNNING THE WHOLE FUCKING SUITE WITHOUT MY
  APPROVAL is not." Rust builds are slow: a brief orders the named tests, never a suite.

## no-full-builds
- **No full builds for the sake of tests to commit (KIT-D209, supersedes KIT-D104; there is no
  five-minute rule).** His words: "Only tests that affect the commit are ran/created and ran." and
  "It is only required that commits have compartmentalized coverage." A push checks that coverage
  exists and compiles nothing. Other agents share the machine: size every build for that.

## no-waiting
How a long build, test or program run is started, read and handed over: `docs/wait-rule.md`.

## in-docker
- Run builds/tests inside Docker when the project uses it. Node.js for bulk scripts.
