//! Cargo's file names. Cargo names an artifact `<crate>-<hash>[.ext]` and rustc an incremental folder `<crate>-<hash>`; every
//! file of one compiled unit carries the same hash.

use std::sync::LazyLock;

use regex::Regex;

static ARTIFACT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)-([0-9a-f]{16})([.].*)?$").expect("fixed pattern"));
static SESSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)-([0-9a-z]{8,14})([.].*)?$").expect("fixed pattern"));
const LIB_ENDS: [&str; 5] = [".rlib", ".rmeta", ".a", ".so", ".dylib"];
const LIB_START: &str = "lib";

/// Whose hash a name ends in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Artifact,
    Incremental,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// The crate, without the `lib` a library's file begins with.
    pub of_crate: String,
    pub hash: String,
}

pub fn parse_name(name: &str, hash: Hash) -> Option<Named> {
    let pattern = match hash {
        Hash::Artifact => &ARTIFACT,
        Hash::Incremental => &SESSION,
    };
    let found = pattern.captures(name)?;
    let end = found.get(3).map_or("", |end| end.as_str());
    let of_crate = &found[1];
    let of_crate = of_crate.strip_prefix(LIB_START).filter(|_| LIB_ENDS.contains(&end)).unwrap_or(of_crate);
    Some(Named { of_crate: of_crate.to_string(), hash: found[2].to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_split_at_its_hash() {
        const HASH: &str = "aaaaaaaaaaaaaaaa";
        let parsed = |name: &str, hash| parse_name(name, hash).map(|named| (named.of_crate, named.hash));
        let named = |of_crate: &str, hash: &str| Some((of_crate.to_string(), hash.to_string()));
        assert_eq!(parsed(&format!("libserde-{HASH}.rlib"), Hash::Artifact), named("serde", HASH));
        assert_eq!(parsed(&format!("liblibc-{HASH}.rlib"), Hash::Artifact), named("libc", HASH));
        assert_eq!(parsed(&format!("libtool-{HASH}.exe"), Hash::Artifact), named("libtool", HASH));
        assert_eq!(parsed("libfoo.rlib", Hash::Artifact), None);
        assert_eq!(parsed("game-1a2b3c4d5e6f7", Hash::Incremental), named("game", "1a2b3c4d5e6f7"));
        assert_eq!(parsed("notes", Hash::Incremental), None);
    }
}
