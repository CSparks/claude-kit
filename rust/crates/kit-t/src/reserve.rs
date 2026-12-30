//! An id no other writer of the machine can take too (scripts/id-reserve.mjs). Taking one leaves an empty-handed marker file
//! named by it in the temporary folder, which only the first writer can create. An id once taken is never given again.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::private_dir::safe_folder;
use kit_base::stat_cache::cache_dir;
use kit_store::command::{file_error, Call};
use kit_store::tickets::id_utils::{format_item_id, max_num, read_id_config, scan_stores_cached};
use sha1::{Digest, Sha1};

const FOLDER: &str = "claude-kit-id-reserve";
const NAME_BYTES: usize = 8;
const TRIES: u64 = 10_000;

/// The folder of a project's markers. Its name is known to everyone, so one that is a link or another user's is refused.
fn own_folder(temp: &str, project: &str) -> Result<String, String> {
    let shared = jspath::join(Style::native(), &[temp, FOLDER]);
    let folder = jspath::join(Style::native(), &[&shared, project]);
    for dir in [&shared, &folder] {
        if !safe_folder(dir) {
            return Err(format!("{dir} cannot keep the ids taken: it could not be made, is a link, or another user can write into it"));
        }
    }
    Ok(folder)
}

/// The next free id of `store` in the project at `root`.
pub fn reserve(call: &Call, root: &str, store: &str) -> Result<String, String> {
    let ai = jspath::join(Style::native(), &[root, ".ai"]);
    let ids = read_id_config(Path::new(&ai));
    if ids.key.is_empty() {
        let config = jspath::join(Style::native(), &[&ai, "config.yml"]);
        return Err(format!("no ids.key in {config} — add an ids block (ids: key: ABC, pad: 3)"));
    }
    let highest = max_num(&scan_stores_cached(&ai, &cache_dir(&call.env, &call.kit_root)), store);
    let project = Sha1::digest(call.resolve(root).to_lowercase().as_bytes());
    let project: String = project.iter().take(NAME_BYTES).map(|byte| format!("{byte:02x}")).collect();
    let folder = own_folder(&call.env.temp_dir(), &project)?;
    for number in (highest + 1)..=(highest + TRIES) {
        let id = format_item_id(&ids.key, store, number, ids.pad);
        let marker = jspath::join(Style::native(), &[&folder, &id]);
        match fs::OpenOptions::new().write(true).create_new(true).open(&marker) {
            Ok(mut file) => {
                file.write_all(std::process::id().to_string().as_bytes()).map_err(|why| file_error(&why, "write", &marker))?;
                return Ok(id);
            }
            Err(why) if why.kind() == ErrorKind::AlreadyExists => {}
            Err(why) => return Err(file_error(&why, "open", &marker)),
        }
    }
    Err(format!("could not reserve a free {store} id after {TRIES} attempts"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(at: &Path, to: &Path) {
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([at, to]).output().expect("cmd").status.success());
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).expect("a link");
    }

    #[test]
    fn a_link_put_where_the_ids_are_kept_is_not_followed() {
        let home = std::env::temp_dir().join(format!("kit-t-reserve-{}", std::process::id()));
        let elsewhere = home.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        let temp = |name: &str| home.join(name).to_string_lossy().into_owned();
        assert!(Path::new(&own_folder(&temp("free"), "p").unwrap()).is_dir());
        fs::create_dir_all(home.join("shared")).unwrap();
        link(&home.join("shared").join(FOLDER), &elsewhere);
        fs::create_dir_all(home.join("project").join(FOLDER)).unwrap();
        link(&home.join("project").join(FOLDER).join("p"), &elsewhere);
        for planted in ["shared", "project"] {
            assert!(own_folder(&temp(planted), "p").unwrap_err().contains("is a link"), "{planted}");
        }
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
        fs::remove_dir_all(&home).unwrap();
    }
}
