//! Which mentions of a name in a Rust source mean something local: a `let`, a parameter, a loop variable or an item declared
//! in the block (KIT-T2621).
//!
//! What this cannot read with certainty stays a mention: a binding of `matches!`, an arm after one whose end is not plain, a
//! text whose brackets do not pair.

use std::ops::Range;
use std::sync::LazyLock;

use kit_broker::rust_modules::code_only;
use regex::Regex;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Function,
    Module,
    /// The body of an `impl` or a trait: what it declares is reached through the type alone.
    Members,
    Other,
}

struct Block {
    open: usize,
    close: usize,
    kind: Kind,
    /// The text of the statement that opens it.
    head: Range<usize>,
}

/// Where the name means `local`.
struct Scope {
    range: Range<usize>,
    /// A variable, which a function declared inside its scope does not see.
    variable: bool,
}

struct Source<'a> {
    code: &'a str,
    name: &'a str,
    blocks: Vec<Block>,
}

/// A pattern that holds the name looked for.
fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

fn fixed(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static FUNCTION: LazyLock<Regex> = LazyLock::new(|| fixed(r"\bfn\s+\w+"));
static MODULE: LazyLock<Regex> = LazyLock::new(|| fixed(r"\bmod\s+\w+\s*$"));
static MEMBERS: LazyLock<Regex> = LazyLock::new(|| fixed(r"(?:^|[\s\]])(?:impl|trait)\b"));
/// What opens a block of its own inside a condition, or ends the guard of an arm.
static INNER: LazyLock<Regex> = LazyLock::new(|| fixed(r"\b(?:match|if|loop|unsafe)\b|=>"));
/// The head of a block of arms, with what it matches on.
static MATCH: LazyLock<Regex> = LazyLock::new(|| fixed(r"^(?s:.*)\bmatch\b(?P<value>[^{};]*)$"));
static GUARD: LazyLock<Regex> = LazyLock::new(|| fixed(r"\bif\b"));
static LET: LazyLock<Regex> = LazyLock::new(|| fixed(r"\blet\s"));
static CONDITION: LazyLock<Regex> = LazyLock::new(|| fixed(r"(?:\b(?:if|while)|&&)$"));
static FOR: LazyLock<Regex> = LazyLock::new(|| fixed(r"\bfor\s+((?:[^{};]|\{[^{};]*\})*?)\s+in\b"));
static CLOSURE: LazyLock<Regex> = LazyLock::new(|| fixed(r"(?:[(,=;{>]|\bmove|\breturn)\s*\|((?:[^|{};]|\{[^|{};]*\})*)\|"));
/// What follows a name that is a module's.
static PATH: LazyLock<Regex> = LazyLock::new(|| fixed(r"^\s*::\s*[A-Za-z_{*]"));

fn kind_of(head: &str) -> Kind {
    if FUNCTION.is_match(head) {
        Kind::Function
    } else if MODULE.is_match(head) {
        Kind::Module
    } else if MEMBERS.is_match(head) {
        Kind::Members
    } else {
        Kind::Other
    }
}

/// Every pair of braces; None when the brackets do not pair.
fn blocks(code: &str) -> Option<Vec<Block>> {
    // Each open bracket, with where the statement now read inside it begins.
    let mut open: Vec<(u8, usize, usize)> = vec![(b' ', 0, 0)];
    let mut found = Vec::new();
    for (at, byte) in code.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => open.push((byte, at, at + 1)),
            b')' | b']' | b'}' => {
                let (opener, from, _) = open.pop()?;
                if !matches!((opener, byte), (b'(', b')') | (b'[', b']') | (b'{', b'}')) {
                    return None;
                }
                let around = open.last_mut()?;
                if byte == b'}' {
                    found.push(Block { open: from, close: at, kind: kind_of(&code[around.2..from]), head: around.2..from });
                    around.2 = at + 1;
                }
            }
            b';' => open.last_mut()?.2 = at + 1,
            _ => {}
        }
    }
    (open.len() == 1).then_some(found)
}

/// The first place from `from` on, outside any bracket opened since, where `is_end` holds; or the bracket that closes the
/// one `from` is in, or the end of the text.
fn end_of(code: &str, from: usize, is_end: impl Fn(&[u8], usize) -> bool) -> usize {
    let bytes = code.as_bytes();
    let mut depth = 0usize;
    for at in from..bytes.len() {
        if depth == 0 && is_end(bytes, at) {
            return at;
        }
        match bytes[at] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return at,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
    }
    bytes.len()
}

/// The `:` before a type, not half of a `::`.
fn is_type_colon(bytes: &[u8], at: usize) -> bool {
    bytes[at] == b':' && bytes.get(at + 1) != Some(&b':') && (at == 0 || bytes[at - 1] != b':')
}

impl Source<'_> {
    fn around(&self, at: usize) -> Option<&Block> {
        self.blocks.iter().filter(|block| block.open < at && at < block.close).max_by_key(|block| block.open)
    }

    /// Whether the pattern in `range` binds the name.
    fn binds(&self, range: &Range<usize>) -> bool {
        let text = &self.code[range.clone()];
        text.contains(self.name) && pattern(&format!(r"(?:^|[^:.\w]|[^:]:)\s*\b{}\s*(?:$|[,)\]}}@|])", self.name)).is_some_and(|found| found.is_match(text))
    }

    /// The patterns of a parameter list, without their types.
    fn parameters(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let mut from = range.start;
        let mut found = Vec::new();
        while from < range.end {
            let end = end_of(self.code, from, |bytes, at| bytes[at] == b',').min(range.end);
            found.push(from..end_of(self.code, from, is_type_colon).min(end));
            from = end + 1;
        }
        found
    }

    /// The parameter list of the function a block's head declares.
    fn parameter_list(&self, head: &Range<usize>) -> Option<Range<usize>> {
        let text = &self.code[head.clone()];
        let start = head.start + FUNCTION.find(text)?.end();
        let bytes = self.code.as_bytes();
        let mut generics = 0usize;
        for at in start..head.end {
            match bytes[at] {
                b'<' => generics += 1,
                b'>' if bytes[at - 1] != b'-' => generics = generics.checked_sub(1)?,
                b'(' if generics == 0 => return Some(at + 1..end_of(self.code, at + 1, |_, _| false)),
                _ => {}
            }
        }
        None
    }

    /// The body that follows a condition or a loop's head at `from`; None when the head holds a block of its own.
    fn body_after(&self, from: usize) -> Option<Range<usize>> {
        let open = end_of(self.code, from, |bytes, at| bytes[at] == b'{');
        let block = self.blocks.iter().find(|block| block.open == open)?;
        (!INNER.is_match(&self.code[from..open])).then_some(block.open..block.close)
    }

    /// The pattern of each arm of a `match`, and its guard and value, which see what it binds. Ends at the first arm whose end
    /// it is not sure of: one that has no comma after an `if` or a `match`, or a comma between two types.
    fn arms(&self, block: &Block) -> Vec<(Range<usize>, Range<usize>)> {
        let is_arrow = |bytes: &[u8], at: usize| bytes[at..].starts_with(b"=>");
        let is_comma = |bytes: &[u8], at: usize| bytes[at] == b',';
        let after_space = |from: usize| from + self.code[from..].len() - self.code[from..].trim_start().len();
        let (mut from, mut found) = (block.open + 1, Vec::new());
        loop {
            let arrow = end_of(self.code, from, is_arrow);
            if arrow >= block.close || end_of(self.code, from, is_comma) < arrow {
                return found;
            }
            let value = after_space(arrow + "=>".len());
            let own = self.blocks.iter().find(|inner| inner.open == value);
            let end = own.map_or_else(|| end_of(self.code, value, is_comma), |own| own.close + 1);
            if own.is_none() && end_of(self.code, value, is_arrow) < end {
                return found;
            }
            let guard = GUARD.find(&self.code[from..arrow]).map_or(arrow, |guard| from + guard.start());
            found.push((from..guard, guard..end));
            let next = after_space(end);
            from = if self.code[next..].starts_with(',') { next + 1 } else { next };
        }
    }

    /// The items of the name declared inside a block, which all of that block sees.
    fn items(&self) -> Option<Vec<Scope>> {
        let declared = pattern(&format!(
            r"[;{{}}\]]\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:const|async|unsafe)\s+)*(?:fn|const|static(?:\s+mut)?|struct|enum|type|trait)\s+({})\b",
            self.name
        ))?;
        let names = declared.captures_iter(self.code).filter_map(|found| found.get(1));
        let blocks = names.filter_map(|name| self.around(name.start())).filter(|block| block.kind != Kind::Members);
        Some(blocks.map(|block| Scope { range: block.open..block.close, variable: false }).collect())
    }

    /// Each pattern that binds the name to a variable, and where the variable is seen.
    fn variables(&self) -> Option<Vec<(Range<usize>, Range<usize>)>> {
        let mut found = Vec::new();
        for start in LET.find_iter(self.code) {
            let bound = start.end()..end_of(self.code, start.end(), |bytes, at| is_type_colon(bytes, at) || matches!(bytes[at], b'=' | b';'));
            let before = self.code[..start.start()].trim_end();
            let seen = if CONDITION.is_match(before) {
                self.body_after(bound.end)
            } else {
                // The value of a `let` does not see its variable.
                let end = end_of(self.code, bound.end, |bytes, at| bytes[at] == b';');
                self.around(start.start()).filter(|block| end < block.close).map(|block| end..block.close)
            };
            found.extend(seen.map(|seen| (bound, seen)));
        }
        for start in FOR.captures_iter(self.code) {
            let (whole, bound) = (start.get(0)?, start.get(1)?);
            found.extend(self.body_after(whole.end()).map(|seen| (bound.range(), seen)));
        }
        for block in self.blocks.iter().filter(|block| block.kind == Kind::Function) {
            let bound = self.parameter_list(&block.head).map(|list| self.parameters(list)).unwrap_or_default();
            found.extend(bound.into_iter().map(|bound| (bound, block.open..block.close)));
        }
        for start in CLOSURE.captures_iter(self.code) {
            let (whole, bound) = (start.get(0)?, start.get(1)?);
            let body = whole.end()..end_of(self.code, whole.end(), |bytes, at| matches!(bytes[at], b',' | b';'));
            found.extend(self.parameters(bound.range()).into_iter().map(|bound| (bound, body.clone())));
        }
        let is_match = |block: &&Block| MATCH.captures(&self.code[block.head.clone()]).is_some_and(|head| !INNER.is_match(&head["value"]));
        found.extend(self.blocks.iter().filter(is_match).flat_map(|block| self.arms(block)));
        found.retain(|(bound, _)| self.binds(bound));
        Some(found)
    }

    /// Whether the mention at `at` is in `scope`, and in no function or module inside it that does not see it.
    fn is_seen(&self, scope: &Scope, at: usize) -> bool {
        let hides = |block: &&Block| block.kind == Kind::Module || (scope.variable && block.kind == Kind::Function);
        let inside = |block: &Block| block.open > scope.range.start && block.open < at && at < block.close;
        scope.range.contains(&at) && !self.blocks.iter().filter(hides).any(inside)
    }
}

/// `text` with every mention of `name` that means something local written over, each line where it was. `function`: the item
/// looked for is one, so a variable can take its name, and `name::other` is a module's.
pub(crate) fn without_local(text: &str, name: &str, function: bool) -> String {
    if !text.contains(name) {
        return text.to_string();
    }
    let code = code_only(text);
    let Some(blocks) = blocks(&code) else { return text.to_string() };
    let source = Source { code: &code, name, blocks };
    let mut scopes = source.items().unwrap_or_default();
    if function {
        for (bound, seen) in source.variables().unwrap_or_default() {
            scopes.extend([bound, seen].map(|range| Scope { range, variable: true }));
        }
    }
    let Some(mention) = pattern(&format!(r"\b{name}\b")) else { return text.to_string() };
    let mut out = text.to_string();
    for found in mention.find_iter(&code) {
        let pathed = code[..found.start()].trim_end().ends_with("::");
        let is_module = function && PATH.is_match(&code[found.end()..]);
        if is_module || (!pathed && scopes.iter().any(|scope| source.is_seen(scope, found.start()))) {
            out.replace_range(found.range(), &"_".repeat(found.len()));
        }
    }
    out
}
