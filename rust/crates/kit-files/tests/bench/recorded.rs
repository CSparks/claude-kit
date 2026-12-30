//! What a command answered to each line of a test, in `recorded/<name>.json` beside the test. The first record of a command
//! that was a script was taken while both answered alike, so it is what the script said. `KIT_RECORD=1` writes the files
//! anew: for a change of an answer that is wanted.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

pub struct Recorded {
    file: PathBuf,
    known: Vec<Value>,
    said: RefCell<Vec<Value>>,
}

fn is_recording() -> bool {
    std::env::var("KIT_RECORD").is_ok_and(|on| on == "1")
}

impl Recorded {
    pub fn new(folder: &str, name: &str) -> Recorded {
        let file = PathBuf::from(folder).join(format!("{name}.json"));
        let read = || serde_json::from_str(&fs::read_to_string(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()))).expect("a list");
        Recorded { known: if is_recording() { Vec::new() } else { read() }, file, said: RefCell::default() }
    }

    /// The next answer of the test is the one on record.
    pub fn check(&self, answer: Value) {
        let mut said = self.said.borrow_mut();
        if !is_recording() {
            assert_eq!(Some(&answer), self.known.get(said.len()), "against {}, answer {}", self.file.display(), said.len());
        }
        said.push(answer);
    }
}

impl Drop for Recorded {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let said = self.said.borrow();
        if is_recording() {
            fs::create_dir_all(self.file.parent().expect("a folder")).expect("the records' folder");
            fs::write(&self.file, serde_json::to_string_pretty(&*said).expect("text") + "\n").expect("the record");
        } else {
            assert_eq!(said.len(), self.known.len(), "{} holds more answers than the test asked for", self.file.display());
        }
    }
}
