//! An id no other writer of the machine can take too (scripts/id-reserve.mjs). Taking one leaves an empty-handed marker file
//! named by it in the temporary folder, which only the first writer can create. An id once taken is never given again.

use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_base::private_dir::safe_folder;
use kit_base::stat_cache::cache_dir;
use kit_store::command::{file_error, Call};
use kit_store::tickets::id_utils::{format_item_id, id_from_filename, max_num, read_id_config, scan_stores_cached, subdirs};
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

/// The ids of one store of a project.
pub struct Ids<'a> {
    call: &'a Call,
    /// The project's store folder, which holds its settings.
    ai: &'a str,
    /// The folder whose name the markers are kept under.
    owner: &'a str,
    store: &'a str,
    /// What the project's ids start with, "" when its settings do not say.
    pub key: String,
    pad: usize,
}

impl<'a> Ids<'a> {
    pub fn of(call: &'a Call, ai: &'a str, owner: &'a str, store: &'a str) -> Ids<'a> {
        let known = read_id_config(Path::new(ai));
        Ids { call, ai, owner, store, key: known.key, pad: known.pad }
    }

    /// The highest number an item of the store has.
    pub fn highest(&self) -> u64 {
        max_num(&scan_stores_cached(self.ai, &cache_dir(&self.call.env, &self.call.kit_root)), self.store)
    }

    /// The ids the files of the store are named by. A folder that is there and cannot be read is an error.
    fn held(&self) -> Result<HashSet<String>, String> {
        let mut held = HashSet::new();
        for folder in subdirs(self.store) {
            let folder = jspath::join(Style::native(), &[self.ai, &folder]);
            match local_files::entries(&folder) {
                Ok(entries) => held.extend(entries.map(|entry| id_from_filename(&entry.file_name().to_string_lossy()).to_string())),
                Err(why) if why.kind() == ErrorKind::NotFound => {}
                Err(why) => return Err(file_error(&why, "scandir", &folder)),
            }
        }
        Ok(held)
    }

    /// Takes the first free id above `number`.
    pub fn above(&self, number: u64) -> Result<String, String> {
        self.taken(number).map(|(_, id)| id)
    }

    /// [`Ids::above`] with its number.
    fn taken(&self, number: u64) -> Result<(u64, String), String> {
        let project = Sha1::digest(self.call.resolve(self.owner).to_lowercase().as_bytes());
        let project: String = project.iter().take(NAME_BYTES).map(|byte| format!("{byte:02x}")).collect();
        let folder = own_folder(&self.call.env.temp_dir(), &project)?;
        for number in (number + 1)..=(number + TRIES) {
            let id = format_item_id(&self.key, self.store, number, self.pad);
            let marker = jspath::join(Style::native(), &[&folder, &id]);
            match fs::OpenOptions::new().write(true).create_new(true).open(&marker) {
                Ok(mut file) => {
                    file.write_all(std::process::id().to_string().as_bytes()).map_err(|why| file_error(&why, "write", &marker))?;
                    return Ok((number, id));
                }
                Err(why) if why.kind() == ErrorKind::AlreadyExists => {}
                Err(why) => return Err(file_error(&why, "open", &marker)),
            }
        }
        Err(format!("could not reserve a free {} id after {TRIES} attempts", self.store))
    }

    /// Takes the next free id. A number taken by a file the scan for the highest one missed is passed over.
    pub fn next(&self) -> Result<String, String> {
        if self.key.is_empty() {
            let config = jspath::join(Style::native(), &[self.ai, "config.yml"]);
            return Err(format!("no ids.key in {config} — add an ids block (ids: key: ABC, pad: 3)"));
        }
        let (mut number, mut id) = self.taken(self.highest())?;
        let held = self.held()?;
        while held.contains(&id) {
            (number, id) = self.taken(number)?;
        }
        Ok(id)
    }
}

/// The next free id of `store` in the project at `root`.
pub fn reserve(call: &Call, root: &str, store: &str) -> Result<String, String> {
    Ids::of(call, &jspath::join(Style::native(), &[root, ".ai"]), root, store).next()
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

    /// A folder behind a link is one the scan for the highest number does not go into.
    #[test]
    fn a_number_some_file_has_is_passed_over_and_an_unreadable_folder_is_an_error() {
        let home = std::env::temp_dir().join(format!("kit-t-reserve-held-{}", std::process::id()));
        let text = |path: std::path::PathBuf| path.to_string_lossy().into_owned();
        let (ai, elsewhere) = (home.join(".ai"), home.join("elsewhere"));
        fs::create_dir_all(&ai).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(home.join("temp")).unwrap();
        fs::write(ai.join("config.yml"), "ids:\n  key: ZZ\n  pad: 3\n").unwrap();
        for name in ["ZZ-D001-one.md", "ZZ-D002.md", "ZZ-D004-four.md"] {
            fs::write(elsewhere.join(name), "---\nid: x\n---\n").unwrap();
        }
        link(&ai.join("decisions"), &elsewhere);
        fs::write(ai.join("notes"), "no folder").unwrap();
        let temp = text(home.join("temp"));
        let env = kit_base::Env::from_pairs([("TEMP", temp.as_str()), ("TMP", &temp), ("TMPDIR", &temp), ("CLAUDE_KIT_CACHE_DIR", &temp)]);
        let call = Call::new(Vec::new(), text(home.clone()), env, text(home.clone()), 0);
        assert_eq!(reserve(&call, &call.cwd, "decisions"), Ok("ZZ-D003".to_string()));
        assert_eq!(reserve(&call, &call.cwd, "decisions"), Ok("ZZ-D005".to_string()));
        assert!(reserve(&call, &call.cwd, "notes").is_err_and(|why| why.contains("notes")));
        assert_eq!(reserve(&call, &call.cwd, "tickets"), Ok("ZZ-T001".to_string()));
        fs::remove_dir_all(&home).unwrap();
    }
}
