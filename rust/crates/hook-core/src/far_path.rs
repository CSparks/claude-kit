//! A call of a file tool whose path leads off the local drives, or that Windows opens otherwise than it is written, is
//! refused here, before any check: no check opens such a path, and none has to say what it stands for.

use kit_base::local_path::LocalPath;

use crate::call::Call;

pub const CHECK_ID: &str = "local-path";
const FILE_TOOLS: [&str; 7] = ["Read", "Write", "Edit", "MultiEdit", "NotebookEdit", "Grep", "Glob"];
const PATH_FIELDS: [&str; 3] = ["file_path", "notebook_path", "path"];

/// The path of the call's tool that is not opened, None where every one is a file of a local drive.
pub(crate) fn far_path(call: &Call) -> Option<&str> {
    if !FILE_TOOLS.contains(&call.payload.tool_name()) {
        return None;
    }
    let from = Some(call.payload.cwd()).filter(|cwd| !cwd.is_empty()).unwrap_or(&call.cwd);
    let named = PATH_FIELDS.iter().map(|field| call.payload.input_text(field)).filter(|path| !path.is_empty());
    named.into_iter().find(|path| !LocalPath::of(path, from).is_some_and(|path| path.stays_local()))
}

pub(crate) fn refusal(path: &str) -> String {
    format!(
        "BLOCKED: {path} is no plain path of a local drive (check-id {CHECK_ID}, KIT-T2574).\n\
         Refused: a network or device path, a link that leads to one, a name that ends in a dot or a space, a colon after the drive.\n\
         Name the file by its own path. A file on another machine is copied to a local folder first.\n"
    )
}
