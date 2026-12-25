//! What the checks found and what the agent reads.

use kit_store::exclusions::exclude_footer;

/// `id` names the check, so its message says how to exclude from it.
pub struct Finding {
    pub id: &'static str,
    pub message: String,
}

impl Finding {
    pub fn new(id: &'static str, message: String) -> Finding {
        Finding { id, message }
    }
}

fn listed(findings: &[Finding], transcript: &str) -> String {
    findings.iter().map(|f| format!("-- {}{}", f.message, exclude_footer(f.id, transcript))).collect::<Vec<_>>().join("\n")
}

pub fn warning_text(file: &str, warnings: &[Finding], transcript: &str) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    format!("WARN pre-write ({file}):\n{}\n", listed(warnings, transcript))
}

pub fn blocked_text(file: &str, violations: &[Finding], transcript: &str) -> Option<String> {
    (!violations.is_empty()).then(|| {
        format!(
            "\nBLOCKED: pre-write check failed for {file}\n\n{}\nFix before the write proceeds; if you believe it is a false positive, exclude it (above) or STOP and discuss.\n",
            listed(violations, transcript)
        )
    })
}
