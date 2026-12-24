//! A shell line that provably writes nothing, judged piece by piece (hooks/lib/read-only-line.mjs): every piece, cut on
//! every operator with quoting ignored, is inert, an `xargs` of an inert command, or a `find` that only searches and
//! prints. Options are read from exact harmless lists: any other dash word gives no read-only verdict, and neither does
//! a program named by a path.

use kit_shell::hits::shell_write_scan::patterns::HARMLESS_REDIRECT;
use kit_shell::judges::inert_command::{is_inert_command, InertCall};
use kit_shell::shell_segments::{blind_segments, shell_args};

const XARGS_ALONE: [&str; 7] = ["-0", "-r", "-t", "-x", "-i", "-l", "-e"];
/// The value is the next word, or the rest of this one.
const XARGS_VALUED: [&str; 8] = ["-I", "-n", "-P", "-L", "-d", "-E", "-s", "-a"];

const FIND_ALONE: [&str; 16] = [
    "-H", "-L", "-P", "-a", "-o", "-and", "-or", "-not", "-empty", "-print", "-print0", "-prune", "-ls", "-readable", "-writable", "-executable",
];
const FIND_VALUED: [&str; 17] = [
    "-name", "-iname", "-path", "-ipath", "-regex", "-iregex", "-type", "-maxdepth", "-mindepth", "-mtime", "-mmin", "-newer", "-size", "-user", "-group", "-perm", "-printf",
];

/// The program a word names when it is a bare name, "" for one named by a path.
fn program(word: &str) -> String {
    let name = word.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    if name.contains(['\\', '/']) { String::new() } else { name.to_string() }
}

/// The words of the command an `xargs` runs, None when an option before it is not one of the listed ones.
fn xargs_command(words: &[String]) -> Option<&[String]> {
    let mut at = 1;
    while let Some(word) = words.get(at).filter(|word| word.starts_with('-')) {
        let word = word.as_str();
        if XARGS_ALONE.contains(&word) {
            at += 1;
        } else if XARGS_VALUED.contains(&word) {
            at += 2;
        } else if XARGS_VALUED.iter().any(|flag| word.starts_with(flag)) {
            at += 1;
        } else {
            return None;
        }
    }
    words.get(at..)
}

fn find_only_reads(words: &[String]) -> bool {
    let mut at = 1;
    while let Some(word) = words.get(at) {
        let word = word.as_str();
        if FIND_VALUED.contains(&word) {
            at += 2;
        } else if FIND_ALONE.contains(&word) || !word.starts_with('-') {
            at += 1;
        } else {
            return false;
        }
    }
    true
}

fn redirects(text: &str) -> bool {
    HARMLESS_REDIRECT.replace_all(text, " ").contains('>')
}

fn piece_reads_only(piece: &str, call: &InertCall) -> bool {
    let words = shell_args(piece);
    let Some(first) = words.first() else { return true };
    match program(first).as_str() {
        "xargs" => xargs_command(&words).is_some_and(|inner| {
            let text = inner.join(" ");
            !inner.is_empty() && !redirects(&text) && is_inert_command(&text, call)
        }),
        "find" => find_only_reads(&words),
        _ => is_inert_command(piece, call),
    }
}

pub fn read_only_line(command: &str, call: &InertCall) -> bool {
    if call.shell == "powershell" || redirects(command) {
        return false;
    }
    let pieces: Vec<String> = blind_segments(command).iter().map(|piece| piece.text.trim().to_string()).filter(|text| !text.is_empty()).collect();
    !pieces.is_empty() && pieces.iter().all(|piece| piece_reads_only(piece, call))
}
