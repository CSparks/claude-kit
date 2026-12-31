//! The shape of a function's signature and the calls that fit it, read from the text alone.

use kit_broker::rust_modules::code_only;

const NAME: fn(char) -> bool = |c| c.is_alphanumeric() || c == '_';

/// A function as its callers see it: a parameter's own name is no part of it.
#[derive(Debug, PartialEq)]
pub(crate) struct Signature {
    pub name: String,
    /// Everything but the layout and the parameters' names.
    shape: String,
    /// What a call by `.name(..)` or `name(..)` passes.
    pub arguments: usize,
    pub method: bool,
}

fn without_layout(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `text` with its named lifetimes blanked: a caller names none. `'static` asks something of it.
fn without_lifetimes(text: &str) -> String {
    let mut left = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\'') {
        let name = &rest[at + 1..];
        let name = &name[..name.find(|c| !NAME(c)).unwrap_or(name.len())];
        left.push_str(&rest[..at]);
        left.push_str(if name == "static" { "'static " } else { " " });
        rest = &rest[at + 1 + name.len()..];
    }
    left + rest
}

/// Where the parameter list behind a function's name and its type parameters opens.
fn list_opens(head: &str) -> Option<usize> {
    let (mut angles, mut before) = (0i32, ' ');
    for (at, c) in head.char_indices() {
        match c {
            '(' if angles == 0 => return Some(at),
            '<' => angles += 1,
            '>' if before != '-' => angles -= 1,
            _ => {}
        }
        before = c;
    }
    None
}

/// Where the bracket at `opens` closes.
fn closes(text: &str, opens: usize) -> Option<usize> {
    let mut depth = 0i32;
    text[opens..].char_indices().find_map(|(at, c)| {
        depth += i32::from(matches!(c, '(' | '[' | '{')) - i32::from(matches!(c, ')' | ']' | '}'));
        (depth == 0).then_some(opens + at)
    })
}

/// The places of the commas of a list that stand in no bracket; `angles`: `<` and `>` are brackets too.
fn commas(list: &str, angles: bool) -> Vec<usize> {
    let (mut depth, mut before, mut found) = (0i32, ' ', Vec::new());
    for (at, c) in list.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '<' if angles => depth += 1,
            '>' if angles && before != '-' && before != '=' => depth -= 1,
            ',' if depth == 0 => found.push(at),
            _ => {}
        }
        before = c;
    }
    found
}

/// The type of a parameter; the receiver as it is written.
fn type_of(parameter: &str) -> String {
    let plain = without_layout(parameter);
    let colon = plain.char_indices().find(|&(at, c)| c == ':' && !plain[at + 1..].starts_with(':') && !plain[..at].ends_with(':'));
    match colon {
        Some((at, _)) if plain[..at].trim_start_matches("mut") != "self" => plain[at + 1..].to_string(),
        _ => plain.strip_prefix("mut").map_or(plain.clone(), str::to_string),
    }
}

fn is_receiver(parameter: &str) -> bool {
    let words: Vec<&str> = parameter.split(|c| !NAME(c)).filter(|word| !word.is_empty()).collect();
    let own = parameter.split(':').next().unwrap_or("");
    words.contains(&"self") && own.trim_end().ends_with("self")
}

/// `head`: a function from its name up to its body, comments blanked.
fn signature(head: &str) -> Option<Signature> {
    let name = &head[..head.find(|c| !NAME(c))?];
    let opens = list_opens(head)?;
    let closes = closes(head, opens)?;
    let list = &head[opens + 1..closes];
    let mut from = 0;
    let mut parameters: Vec<&str> = Vec::new();
    for at in commas(list, true).into_iter().chain([list.len()]) {
        parameters.push(&list[from..at]);
        from = at + 1;
    }
    parameters.retain(|one| !one.trim().is_empty());
    let method = parameters.first().is_some_and(|first| is_receiver(first));
    let types: Vec<String> = parameters.iter().map(|one| type_of(one)).collect();
    let mut before = without_layout(&head[..opens]);
    while let Some(at) = before.find("<,") {
        before.remove(at + 1);
    }
    let shape = format!("{}({}){}", before.replace("<>", ""), types.join(","), without_layout(&head[closes + 1..]));
    (!name.is_empty()).then(|| Signature { name: name.to_string(), shape, arguments: parameters.len() - usize::from(method), method })
}

/// `text` up to the body or the `;` that ends a signature; none when the text stops short of it.
fn head_of(text: &str) -> Option<&str> {
    let mut depth = 0i32;
    text.char_indices()
        .find(|(_, c)| {
            depth += i32::from(matches!(c, '(' | '[')) - i32::from(matches!(c, ')' | ']'));
            depth == 0 && matches!(c, '{' | ';')
        })
        .map(|(at, _)| &text[..at])
}

/// Each `pub` function whose signature `text` holds whole.
pub(crate) fn signatures(text: &str) -> Vec<Signature> {
    let code = code_only(text);
    let public = |at: usize| code[..at].rsplit('\n').next().unwrap_or("").trim_start().starts_with("pub");
    code.match_indices("fn ").filter(|(at, _)| public(*at)).filter_map(|(at, found)| signature(&without_lifetimes(head_of(&code[at + found.len()..])?))).collect()
}

/// How many arguments the list at the start of `code` passes, `source` the same text with its strings; None for one a
/// closure or a type list makes hard to tell.
fn passed(source: &str, code: &str) -> Option<usize> {
    let end = closes(code, 0)?;
    let list = &code[1..end];
    if list.contains('|') || list.contains("::<") {
        return None;
    }
    let commas = commas(list, false);
    let last = source[commas.last().map_or(1, |at| at + 2)..end].trim_start();
    let empty = last.is_empty() || last.starts_with("//") || last.starts_with("/*");
    Some(commas.len() + usize::from(!empty))
}

/// The text behind `code`'s leading `::<..>`, as an offset.
fn past_types(code: &str) -> usize {
    let mut depth = 0i32;
    if !code.starts_with("::<") {
        return 0;
    }
    let close = code.char_indices().find(|&(at, c)| {
        depth += i32::from(c == '<') - i32::from(c == '>' && !code[..at].ends_with('-'));
        c == '>' && depth == 0
    });
    close.map_or(code.len(), |(at, _)| at + 1)
}

/// Whether `source` holds a call of `name` that passes `arguments` of them, or any number with None. A call whose
/// arguments cannot be counted counts; one with another number is another function's, or follows already.
pub(crate) fn calls(source: &str, name: &str, method: bool, arguments: Option<usize>) -> bool {
    if !source.contains(name) {
        return false;
    }
    let code = code_only(source);
    code.match_indices(name).any(|(at, _)| {
        let before = &code[..at];
        let list = at + name.len() + past_types(&code[at + name.len()..]);
        if before.ends_with(NAME) || before.ends_with("fn ") || !code[list..].starts_with('(') {
            return false;
        }
        let dotted = before.trim_end().ends_with('.') && !before.ends_with("..");
        let path = before.ends_with("::");
        let expected = |arguments: usize| arguments + usize::from(path && method);
        let fits = arguments.is_none_or(|arguments| passed(&source[list..], &code[list..]).is_none_or(|passed| passed == expected(arguments)));
        // An edit's text may open with the name, its `.` left out.
        fits && (path || before.trim().is_empty() || dotted == method)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Signature {
        signatures(text).pop().expect("a public function")
    }

    #[test]
    fn a_signature_is_its_types_and_not_its_names() {
        let old = one("pub(super) fn cut<F: Fn(u32, u8) -> u8>(&mut self, part: &[usize], by: F) -> Option<Split> {");
        assert_eq!((old.arguments, old.method), (2, true));
        assert_eq!(old, one("pub(super) fn cut<F: Fn(u32, u8) -> u8>(\n    &mut self,\n    // the cells\n    cells: &[usize],\n    mut by: F,\n) -> Option<Split> {"));
        for other in ["&self, part: &[usize], by: F", "&mut self, part: &[u32], by: F", "&mut self, part: &[usize]"] {
            assert_ne!(old, one(&format!("pub(super) fn cut<F: Fn(u32, u8) -> u8>({other}) -> Option<Split> {{")), "{other}");
        }
        assert_ne!(one("pub fn a(x: u32) -> u8 {"), one("pub fn a(x: u32) -> u16 {"));
        assert_eq!(one("pub fn puts<'a>(&'a self, file: &'a str) -> &'a str {"), one("pub fn puts(&self, file: &str) -> &str {"));
        assert_eq!(one("pub fn puts<'a, T>(file: &'a T) {"), one("pub fn puts<T>(file: &T) {"));
        assert_ne!(one("pub fn puts(file: &'static str) {"), one("pub fn puts(file: &str) {"));
        assert_eq!(one("pub fn at(map: HashMap<u8, u8>, (a, b): (u8, u8)) {").arguments, 2);
        assert_eq!(one("pub fn at(self: Box<Self>, itself: u8) {").arguments, 1);
        assert!(!one("pub fn at(itself: u8) {").method);
    }
}
