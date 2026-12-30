//! The removals that would leave a crate broken for every writer that builds it: one sent after an edit of that crate was
//! refused waits with the batch (KIT-T2548), and a source file is not deleted while a `mod` line still names it (KIT-T2636).

use hook_core::Call;
use hook_file_rules::module_lines::linked_by;
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root_of_file};
use kit_broker::build_globs::is_build_input;
use kit_broker::builds::batch_refusal::{refusal_of_message, refused_earlier_in_batch, BATCH_REFUSAL_S};
use kit_shell::shell_cwd::command_cwd_each;
use kit_shell::shell_segments::{segments, shell_args, shell_of_tool, to_path};
use kit_store::subagent_transcript::sent;

/// What one command takes away.
#[derive(Default)]
struct Taken {
    /// A move may keep the module: `a.rs` to `a/mod.rs`.
    deletes: bool,
    operands: Vec<String>,
}

/// The operands of a command that removes or moves files; none for any other.
fn taken_away(segment: &str) -> Taken {
    let words = shell_args(segment);
    let named = |at: usize| words.get(at).map_or_else(String::new, |word| word.to_ascii_lowercase());
    let (deletes, before) = match named(0).as_str() {
        "rm" | "del" | "erase" | "remove-item" | "ri" => (true, 1),
        "mv" | "move" | "move-item" => (false, 1),
        "git" if matches!(named(1).as_str(), "rm" | "mv") && !words.iter().any(|word| word == "--cached") => (named(1) == "rm", 2),
        _ => return Taken::default(),
    };
    Taken { deletes, operands: words.iter().skip(before).filter(|word| !word.starts_with('-')).cloned().collect() }
}

/// The refusal of a delete that leaves a `mod` line without its file. `gone`: every path the line deletes.
fn still_linked(file: &str, path: &str, gone: &[String], call: &Call, check_id: &str) -> Option<String> {
    let (parent, name) = linked_by(path)?;
    let goes_too = |gone: &String| {
        let gone = jspath::slashed(gone);
        parent.strip_prefix(gone.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    if gone.iter().any(goes_too) || !adopted(&git_root_of_file(path, &call.env)) {
        return None;
    }
    Some(format!(
        "BLOCKED: {file} is not removed: `mod {name};` in {parent} still names it, so no build of the crate would pass, for any writer (check-id {check_id}, KIT-T2636).\n\
         Take that line and the uses out with Edit first, then send this command in a message of its own.\n\
         To put your own uncommitted files aside, new ones too, in one step: `git stash push -u -m <why> -- <each file>`; `git stash pop` brings them back."
    ))
}

pub(crate) fn refusal(call: &Call, writer: &str, check_id: &str) -> Option<String> {
    let shell = shell_of_tool(call.payload.tool_name());
    let line = segments(call.payload.command(), shell);
    let taken: Vec<Taken> = line.parts.iter().map(|part| taken_away(part.text.trim())).collect();
    if taken.iter().all(|taken| taken.operands.is_empty()) {
        return None;
    }
    let folders = command_cwd_each(call.payload.command(), &line.parts, &call.cwd, shell, &call.env);
    let mut paths = Vec::new();
    for (taken, folder) in taken.iter().zip(&folders) {
        paths.extend(taken.operands.iter().map(|file| (file, taken.deletes, jspath::resolve(Style::native(), folder, &[&to_path(file, &call.env)]))));
    }
    let gone: Vec<String> = paths.iter().filter(|(_, deletes, _)| *deletes).map(|(_, _, path)| path.clone()).collect();
    paths.iter().find_map(|(file, deletes, path)| {
        let refused = is_build_input(path).then(|| refused_with_batch(file, path, call, writer, check_id)).flatten();
        refused.or_else(|| deletes.then(|| still_linked(file, path, &gone, call, check_id)).flatten())
    })
}

fn refused_with_batch(file: &str, path: &str, call: &Call, writer: &str, check_id: &str) -> Option<String> {
    // A marker that cannot be read holds nothing back.
    let sent_by = || sent(&call.transcript(), call.payload.tool_use_id());
    let of_message = refusal_of_message(path, writer, sent_by, call.clock.now_ms, &call.env).ok().flatten();
    let earlier = of_message.or_else(|| refused_earlier_in_batch(path, writer, call.clock.now_ms, &call.env).ok().flatten())?;
    Some(format!(
        "BLOCKED: an edit of this crate in the same batch was refused ({}), so {file} is not removed either (check-id {check_id}, KIT-T2548).\nSend the refused edit again, then this command; the refusal lapses {BATCH_REFUSAL_S} s after that edit was refused.",
        earlier["file"].as_str().unwrap_or("")
    ))
}
