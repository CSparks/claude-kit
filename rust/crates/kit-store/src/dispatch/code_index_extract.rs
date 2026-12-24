//! Which files the code index covers (`classify`, scripts/code-index-extract.mjs). Symbol extraction stays JavaScript.

const LANG: &[(&str, &str)] = &[
    ("rs", "rust"), ("wgsl", "wgsl"), ("glsl", "glsl"), ("rhai", "rhai"), ("py", "py"), ("go", "go"), ("java", "java"), ("c", "c"), ("h", "c"),
    ("cpp", "cpp"), ("hpp", "cpp"), ("cc", "cpp"), ("cxx", "cpp"), ("hh", "cpp"), ("hxx", "cpp"), ("ipp", "cpp"), ("inl", "cpp"), ("tpp", "cpp"), ("mm", "cpp"),
    ("s", "asm"), ("asm", "asm"), ("cmake", "cmake"), ("bat", "bat"), ("cmd", "bat"),
    ("js", "js/ts"), ("mjs", "js/ts"), ("cjs", "js/ts"), ("jsx", "js/ts"), ("ts", "js/ts"), ("tsx", "js/ts"), ("vue", "js/ts"), ("svelte", "js/ts"),
    ("cs", "cs"), ("kt", "kt"), ("swift", "swift"), ("rb", "rb"), ("php", "php"), ("sql", "sql"), ("sh", "sh"), ("ps1", "ps1"), ("css", "css"), ("scss", "css"), ("html", "html"),
    ("md", "md"), ("txt", "txt"), ("rst", "rst"), ("toml", "toml"), ("json", "json"), ("yaml", "yaml"), ("yml", "yaml"), ("ron", "ron"), ("ini", "ini"), ("cfg", "ini"),
];
const DOC: &[&str] = &["md", "txt", "rst"];
const CONFIG: &[&str] = &["toml", "json", "yaml", "yml", "ron", "ini", "cfg"];
const SKIP_NAMES: &[&str] = &["package-lock.json", "yarn.lock", "pnpm-lock.yaml"];
const CARGO_LOCK: &str = "Cargo.lock";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Class {
    /// "code", "doc" or "config".
    pub kind: &'static str,
    pub lang: &'static str,
}

/// The kind and language of a repo path, None when it is not indexed.
pub fn classify(path: &str) -> Option<Class> {
    let base = path.rsplit('/').next().unwrap_or(path);
    if SKIP_NAMES.contains(&base) {
        return None;
    }
    if base == CARGO_LOCK {
        return Some(Class { kind: "config", lang: "toml" });
    }
    let ext = path.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()).unwrap_or_default();
    let lang = LANG.iter().find(|(e, _)| *e == ext).map(|(_, lang)| *lang)?;
    let kind = if DOC.contains(&ext.as_str()) {
        "doc"
    } else if CONFIG.contains(&ext.as_str()) {
        "config"
    } else {
        "code"
    };
    Some(Class { kind, lang })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(path: &str) -> Option<(&'static str, &'static str)> {
        classify(path).map(|c| (c.kind, c.lang))
    }

    #[test]
    fn paths_are_classified_by_name_and_extension() {
        assert_eq!(class("a/b.RS"), Some(("code", "rust")));
        assert_eq!(class("README.md"), Some(("doc", "md")));
        assert_eq!(class("x/Cargo.lock"), Some(("config", "toml")));
        assert_eq!(class("x/package-lock.json"), None);
        assert_eq!(class("x/my-yarn.lock"), None);
        assert_eq!(class("a.b/c"), None);
        assert_eq!(class("Makefile"), None);
    }
}
