//! A removal or move of a crate's file sent after an edit of that crate was refused waits with the batch (KIT-T2548):
//! letting it through would take away code whose users were never written.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_broker::build_globs::is_build_input;
use kit_broker::builds::batch_refusal::{refused_earlier_in_batch, refused_in_message, BATCH_REFUSAL_S};
use kit_shell::shell_segments::{segments, shell_args, shell_of_tool, to_path};
use kit_store::subagent_transcript::message_of;

/// The operands of a command that removes or moves files; none for any other.
fn taken_away(segment: &str) -> Vec<String> {
    let words = shell_args(segment);
    let named = |at: usize| words.get(at).map_or_else(String::new, |word| word.to_ascii_lowercase());
    let operands = match named(0).as_str() {
        "rm" | "del" | "erase" | "remove-item" | "ri" | "mv" | "move" | "move-item" => 1,
        "git" if matches!(named(1).as_str(), "rm" | "mv") && !words.iter().any(|word| word == "--cached") => 2,
        _ => return Vec::new(),
    };
    words.iter().skip(operands).filter(|word| !word.starts_with('-')).cloned().collect()
}

pub(crate) fn refusal(call: &Call, writer: &str, check_id: &str) -> Option<String> {
    let shell = shell_of_tool(call.payload.tool_name());
    let line = segments(call.payload.command(), shell);
    let files = line.parts.iter().flat_map(|part| taken_away(part.text.trim()));
    files.into_iter().find_map(|file| {
        let path = jspath::resolve(Style::native(), call.work_dir(), &[&to_path(&file, &call.env)]);
        if !is_build_input(&path) {
            return None;
        }
        // A marker that cannot be read holds nothing back.
        let sent_by = || message_of(&call.transcript(), call.payload.tool_use_id());
        let of_message = refused_in_message(&path, writer, sent_by, call.clock.now_ms, &call.env).ok().flatten();
        of_message.or_else(|| refused_earlier_in_batch(&path, writer, call.clock.now_ms, &call.env).ok().flatten()).map(|earlier| {
            format!(
                "BLOCKED: an edit of this crate in the same batch was refused ({}), so {file} is not removed either (check-id {check_id}, KIT-T2548).\nSend the refused edit again, then this command; the refusal lapses {BATCH_REFUSAL_S} s after that edit was refused.",
                earlier["file"].as_str().unwrap_or("")
            )
        })
    })
}
