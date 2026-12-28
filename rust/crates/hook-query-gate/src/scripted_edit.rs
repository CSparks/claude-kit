//! A segment that edits source with a script. It adds a rule to a call another rule already refuses, so one refusal
//! names both; on its own such a call is judged by the files it changed (check `source-shell-write`).

use std::sync::LazyLock;

use kit_base::Env;
use kit_shell::shell_segments::shell_tokens;
use kit_shell::source_path::is_source_path;
use regex::Regex;

use crate::gate::command_words;
use crate::judge::Block;
use crate::text::{base_name, pattern, unquote};

const ID: &str = "source-shell-write";

/// A call that writes a file, in the code a python or node program is handed. A bare `.write(` is not one: it also
/// prints.
static WRITES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"write_text|write_bytes|writeFile|appendFile|open\([^)]*,\s*(?:mode\s*=\s*)?["'][wax]"#)
});
/// A path written as a string of such code. A bare operand of another command in the call is not one.
static QUOTED_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["']([^\s"']+\.[A-Za-z0-9]{1,6})["']"#));

/// `sed -i` and `perl -i`: a flag group holding `i`, or `--in-place`.
fn in_place(args: &[String]) -> bool {
    args.iter().any(|a| a.starts_with("--in-place") || (a.starts_with('-') && !a.starts_with("--") && a.contains('i')))
}

/// The block for `segment` of `command`, None when it edits no source file by script.
pub fn scripted_edit(segment: &str, command: &str, env: &Env) -> Option<Block> {
    let (tool, args) = command_words(segment);
    let source = |word: &str| is_source_path(unquote(word), env);
    let edits = match base_name(&tool).as_str() {
        "sed" | "perl" => in_place(&args) && args.iter().any(|a| !a.starts_with('-') && source(a)),
        // The program may come as an argument or a heredoc, so its code is looked for in the whole call.
        "python" | "python3" | "py" | "node" => {
            let inline = shell_tokens(segment).iter().any(|a| a == "-c" || a == "-e" || a == "-" || a.starts_with("<<"));
            inline && WRITES.is_match(command) && QUOTED_PATH.captures_iter(command).any(|found| source(&found[1]))
        }
        _ => false,
    };
    edits.then(|| Block {
        id: ID,
        msg: format!(
            "\nBLOCKED: a script that edits source (check-id {ID}): `{segment}`\n  Edit source only with Edit (several Edits for a many-part change) and write a new file with Write. Never python, sed -i, perl -i, node -e or a redirect on a repo path, with any tool: another script is the same fault.\n"
        ),
    })
}
