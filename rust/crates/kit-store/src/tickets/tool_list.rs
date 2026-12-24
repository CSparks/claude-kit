//! The `tools` of an agent definition, read as YAML. Anything that does not read as a list of names gives no list, and a
//! type without a list may write.

use kit_base::jstext;
use yaml_rust2::{Yaml, YamlLoader};

const KEY: &str = "tools";

/// The key's line and the lines that continue it, so a fault elsewhere in the frontmatter does not decide this. `None`
/// for no key or more than one.
fn block(frontmatter: &str) -> Option<String> {
    let starts = |line: &str| line.strip_prefix(KEY).is_some_and(|rest| rest.starts_with(':'));
    let continues = |line: &str| line.is_empty() || line.starts_with([' ', '\t', '#']) || line == "-" || line.starts_with("- ");
    let mut lines = frontmatter.lines();
    let mut block = lines.find(|line| starts(line))?.to_string();
    let mut open = true;
    for line in lines {
        if starts(line) {
            return None;
        }
        open = open && continues(line);
        if open {
            block.push('\n');
            block.push_str(line);
        }
    }
    Some(block)
}

/// The names the definition lists; `None` when unknown, unreadable or everything.
pub fn listed_tools(frontmatter: &str) -> Option<Vec<String>> {
    let documents = YamlLoader::load_from_str(&block(frontmatter)?).ok()?;
    let names: Vec<&str> = match &documents.first()?[KEY] {
        Yaml::String(line) => line.split(',').collect(),
        Yaml::Array(items) => items.iter().map(Yaml::as_str).collect::<Option<_>>()?,
        _ => return None,
    };
    let names: Vec<String> = names.into_iter().map(jstext::trim).filter(|n| !n.is_empty()).map(str::to_string).collect();
    (!names.is_empty() && names.iter().all(|n| n != "*" && is_tool(n))).then_some(names)
}

/// A bare name with an optional `(...)` scope; two names run together are neither.
fn is_tool(entry: &str) -> bool {
    let (name, scoped) = match entry.split_once('(') {
        Some((name, scope)) => (name, scope.ends_with(')')),
        None => (entry, true),
    };
    scoped && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.:*".contains(c))
}
