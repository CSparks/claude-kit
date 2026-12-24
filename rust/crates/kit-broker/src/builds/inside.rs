//! Whether one path lies under a folder, by spelling alone. A caller that must not be led out by a link compares real
//! paths.

use kit_base::jspath::{self, Style};

use crate::path_relative::relative;

pub fn inside(dir: &str, path: &str) -> bool {
    let style = Style::native();
    let rel = relative(style, dir, path);
    !rel.is_empty() && !jspath::is_absolute(style, &rel) && rel.split(['/', '\\']).next() != Some("..")
}
