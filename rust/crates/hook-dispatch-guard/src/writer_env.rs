//! `dispatch-writer-env` (hooks/dispatch-writer-env.mjs): a brief that names a build-writer variable other than the one
//! the build wrapper reads is told the right form. A warning.

use kit_store::writer_env::WRITER_ENV;

use crate::text::pattern;

pub(crate) const WRITER_ENV_CHECK: &str = "dispatch-writer-env";

pub(crate) fn writer_env_warning(prompt: &str) -> Option<String> {
    let mut wrong: Vec<&str> = Vec::new();
    for found in pattern!(r"(?-u:\b)[A-Z0-9_]*BUILD_?WRITER[A-Z0-9_]*(?-u:\b)").find_iter(prompt) {
        if found.as_str() != WRITER_ENV && !wrong.contains(&found.as_str()) {
            wrong.push(found.as_str());
        }
    }
    (!wrong.is_empty()).then(|| {
        format!(
            "NOTE: this brief names {}; the build wrapper reads {WRITER_ENV} only, so the agent's build is refused. Write it as export {WRITER_ENV}='<session|agent>' (PowerShell: $env:{WRITER_ENV} = '<session|agent>').",
            wrong.join(", ")
        )
    })
}
