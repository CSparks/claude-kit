//! The id citation pattern (`<KEY>-<T|D|N|Q|R|E><number>`) every gate builds its own expression from.

pub const ID_CITE_SRC: &str = r"[A-Z][A-Z0-9]+-[TDNQRE][0-9]{1,4}";
