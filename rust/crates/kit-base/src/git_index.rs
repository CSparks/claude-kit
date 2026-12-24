//! The paths git tracks, read from its index file.

const HEADER: usize = 12;
/// Times, mode, size and a SHA-1 name stand before the two flag bytes.
const FLAGS_AT: usize = 60;
const EXTENDED: u16 = 0x4000;
const LENGTH: u16 = 0x0fff;
const CHECKSUM: usize = 20;

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Every tracked path as `git ls-files` lists them, or `None` when only git can read this index: another version or hash,
/// a split or sparse one, or a damaged file.
pub fn tracked_paths(index: &[u8]) -> Option<Vec<&[u8]>> {
    if index.get(..4)? != b"DIRC" || !matches!(number(index, 4)?, 2 | 3) {
        return None;
    }
    let mut at = HEADER;
    let mut paths = Vec::new();
    for _ in 0..number(index, 8)? {
        let flags = u16::from_be_bytes(index.get(at + FLAGS_AT..at + FLAGS_AT + 2)?.try_into().ok()?);
        let name_at = at + FLAGS_AT + if flags & EXTENDED == 0 { 2 } else { 4 };
        let rest = index.get(name_at..)?;
        let path = &rest[..rest.iter().position(|byte| *byte == 0)?];
        // The length in the flags shows that the entry was read at its place.
        if path.len().min(usize::from(LENGTH)) != usize::from(flags & LENGTH) {
            return None;
        }
        paths.push(path);
        // One to eight zero bytes end an entry at a multiple of eight.
        at += (name_at - at + path.len()) / 8 * 8 + 8;
    }
    while at + CHECKSUM < index.len() {
        // `link` keeps entries in another file, `sdir` stands for whole folders.
        if matches!(index.get(at..at + 4)?, b"link" | b"sdir") {
            return None;
        }
        at += 8 + number(index, at + 4)?;
    }
    (at + CHECKSUM == index.len()).then_some(paths)
}
