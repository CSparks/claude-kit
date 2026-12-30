//! A call of a file tool whose path leads off the local drives, or that Windows opens otherwise than it is written, is
//! refused here, before any check: no check opens such a path, and none has to say what it stands for.

use kit_base::local_path::{leaves_the_drives, LocalPath};

use crate::call::Call;

pub const CHECK_ID: &str = "local-path";
const GLOB: &str = "Glob";
const FILE_TOOLS: [&str; 7] = ["Read", "Write", "Edit", "MultiEdit", "NotebookEdit", "Grep", GLOB];
const PATH_FIELDS: [&str; 3] = ["file_path", "notebook_path", "path"];
const WILDCARDS: [char; 4] = ['*', '?', '[', '{'];

fn is_plain(path: &str, from: &str) -> bool {
    LocalPath::of(path, from).is_some_and(|path| path.stays_local())
}

/// The folder a glob starts in, up to the last separator before its first wildcard; "" for one that names none.
fn folder_of(pattern: &str) -> &str {
    let Some(wildcard) = pattern.find(WILDCARDS) else { return pattern };
    pattern[..wildcard].rfind(['/', '\\']).map_or("", |last| &pattern[..=last])
}

/// Whether a glob searched from the folder `from` starts off the local drives.
fn starts_afar(pattern: &str, from: &str) -> bool {
    let folder = folder_of(pattern);
    leaves_the_drives(pattern) || (!folder.is_empty() && !is_plain(folder, from))
}

/// The path of the call's tool that is not opened, None where every one is a file of a local drive.
pub(crate) fn far_path(call: &Call) -> Option<&str> {
    if !FILE_TOOLS.contains(&call.payload.tool_name()) {
        return None;
    }
    let from = Some(call.payload.cwd()).filter(|cwd| !cwd.is_empty()).unwrap_or(&call.cwd);
    let mut named = PATH_FIELDS.iter().map(|field| call.payload.input_text(field)).filter(|path| !path.is_empty());
    if let Some(far) = named.find(|path| !is_plain(path, from)) {
        return Some(far);
    }
    let pattern = Some(call.payload.input_text("pattern")).filter(|_| call.payload.tool_name() == GLOB)?;
    let folder = LocalPath::of(call.payload.input_text("path"), from).map_or_else(|| from.to_string(), LocalPath::into_string);
    starts_afar(pattern, &folder).then_some(pattern)
}

pub(crate) fn refusal(path: &str) -> String {
    format!(
        "BLOCKED: {path} is no plain path of a local drive (check-id {CHECK_ID}, KIT-T2574).\n\
         Refused: a network or device path, a link that leads to one, a name that ends in a dot or a space, a colon after the drive.\n\
         Name the file by its own path. A file on another machine is copied to a local folder first.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glob_is_judged_by_the_folder_it_starts_in() {
        let from = std::env::temp_dir().to_str().expect("a text").to_string();
        for pattern in ["//host/share/*.rs", "//*/x", "//host/share/a.rs"] {
            assert!(starts_afar(pattern, &from), "{pattern}");
        }
        for pattern in [r"\\host\share\*.rs", r"/\host/*", r"\??\UNC\host\share\*", r"\\?\C:\*", "/??/C:/*", "D:/a/nul/*", "D:/a. /*.rs", "D:/a:b/*", "a:b/c/*"] {
            assert_eq!(starts_afar(pattern, &from), cfg!(windows), "{pattern}");
        }
        for pattern in ["", "*", "**/*.rs", "kit-none/**/*.rs", "/kit-none/x.*", "/*", "../*.md", "{a,b}/*.rs", "x.[ch]", "a.b"] {
            assert!(!starts_afar(pattern, &from), "{pattern}");
        }
        assert!(!cfg!(windows) || !starts_afar("D:/a/x.*", &from));
    }
}
