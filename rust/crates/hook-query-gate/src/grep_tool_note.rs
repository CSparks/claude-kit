//! The lines of a source-discovery refusal that depend on which tool was judged (hooks/lib/grep-tool-note.mjs).

pub fn grep_tool_lines(is_grep_tool: bool) -> Vec<String> {
    if !is_grep_tool {
        return Vec::new();
    }
    vec!["  (You called the Grep tool: it is judged as the rg line above, so a directory, a glob or no path is `q code`, never Grep.)".to_string()]
}

pub fn targeted_look_lines(is_grep_tool: bool) -> Vec<String> {
    let lines: &[&str] = if is_grep_tool {
        &["For a TARGETED look once you know the file: a Grep call whose path is ONE file passes, as does the Read tool."]
    } else {
        &[
            "For a TARGETED look once you know the file, use the Grep tool with a path of ONE file, the Glob tool or the Read tool",
            "(never Bash grep: a Bash grep of even one file is `q code <text> --dir <file>`).",
        ]
    };
    lines.iter().map(ToString::to_string).collect()
}
