//! Where each source of a proven copy lands.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use super::Shape;
use crate::js;
use crate::targets::pattern;

pub(super) const ANY_SOURCE_NAME: &str = "any.rs";

static CLIMBS_OUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[\\/]|[A-Za-z]:|~)|(?:^|[\\/])\.\.(?:[\\/]|$)"));

pub(super) fn strip_slash(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
}

fn base_name(path: &str) -> String {
    js::drop_path(strip_slash(path)).into_owned()
}

pub(super) fn shape_of(source: &str, destination: &str) -> Shape {
    Shape {
        sources: vec![source.to_string()],
        destination: destination.to_string(),
        landings: vec![destination.to_string()],
        under: vec![format!("{}/{}", strip_slash(destination), base_name(source))],
        recursive: false,
        directory: None,
    }
}

// Sources copied into a directory: each lands at DIR/<its name>.
fn directory_shape(sources: &[String], dir: &str, name_of: fn(&str) -> String) -> Shape {
    let root = strip_slash(dir);
    let landings: Vec<String> = sources.iter().map(|s| format!("{root}/{}", name_of(s))).collect();
    let destination = match landings.as_slice() {
        [only] => only.clone(),
        _ => root.to_string(),
    };
    Shape {
        sources: sources.to_vec(),
        destination,
        under: landings.clone(),
        landings,
        recursive: false,
        directory: Some(root.to_string()),
    }
}

fn parents_name(source: &str) -> String {
    let mut name = source.replace('\\', "/");
    while let Some(rest) = name.strip_prefix("./") {
        name = rest.to_string();
    }
    name
}

// A recursive copy writes anything beneath its landing path, so each landing is also judged as a directory.
pub(super) fn recursive_shape(mut shape: Shape) -> Shape {
    let directory = shape.directory.iter().filter(|d| !d.is_empty());
    let beneath: Vec<String> = shape
        .landings
        .iter()
        .chain(&shape.under)
        .chain(directory)
        .map(|place| format!("{place}/{ANY_SOURCE_NAME}"))
        .collect();
    shape.recursive = true;
    shape.under.extend(beneath);
    shape
}

// A cp source written as a glob names files whose names are unknown: each lands at <directory>/<any name>, and a pair's
// destination may be a file or a directory, so both are judged.
pub(super) fn with_glob_sources(mut shape: Shape, globs: &HashSet<String>) -> Shape {
    if !shape.sources.iter().any(|s| globs.contains(s)) {
        return shape;
    }
    let dir = shape.directory.clone().unwrap_or_else(|| strip_slash(&shape.destination).to_string());
    let anywhere = format!("{dir}/{ANY_SOURCE_NAME}");
    for (landing, source) in shape.landings.iter_mut().zip(&shape.sources) {
        if globs.contains(source) {
            landing.clone_from(&anywhere);
        }
    }
    if shape.directory.is_some() {
        shape.destination.clone_from(&dir);
    }
    shape.under.push(anywhere);
    shape.directory = Some(dir);
    shape
}

// Only `-t DIR` proves a --parents copy: the directory is named, never guessed from the last operand.
pub(super) fn parents_shape(
    sources: &[String],
    dir: Option<&str>,
    globs: &HashSet<String>,
    recursive: bool,
) -> Option<Shape> {
    let dir = dir?;
    if sources.is_empty() || sources.iter().any(|s| globs.contains(s) || CLIMBS_OUT.is_match(s)) {
        return None;
    }
    let shape = directory_shape(sources, dir, parents_name);
    Some(if recursive { recursive_shape(shape) } else { shape })
}

// -t DIR takes every operand as a source; otherwise the last of several operands is the directory, and two operands are
// a source and a destination. A pair whose destination ends in a slash is a copy into that directory.
pub(super) fn plain_shape(positional: &[String], dir: Option<&str>) -> Option<Shape> {
    if let Some(dir) = dir {
        return (!positional.is_empty()).then(|| directory_shape(positional, dir, base_name));
    }
    match positional {
        [] | [_] => None,
        [source, destination] if destination.ends_with(['\\', '/']) => {
            Some(directory_shape(std::slice::from_ref(source), destination, base_name))
        }
        [source, destination] => Some(shape_of(source, destination)),
        [sources @ .., last] => Some(directory_shape(sources, last, base_name)),
    }
}
