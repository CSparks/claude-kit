//! The standing-rules block (hooks/lib/rule-block.mjs). The rules have their one home in that file, read on every call.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};

pub const RULES_APART_FLAG: &str = "--rules-apart";
pub const RULES_APART_ENV: &str = "CLAUDE_KIT_RULES_APART";

const SOURCE: [&str; 3] = ["hooks", "lib", "rule-block.mjs"];
const TITLE_DECLARATION: &str = "export const RULE_BLOCK_TITLE =";
const RULES_DECLARATION: &str = "export const RULES =";
const BUILD_TITLE_DECLARATION: &str = "export const BUILD_RULES_TITLE =";
const BUILD_RULES_DECLARATION: &str = "export const BUILD_RULES =";

/// A title and its rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rules: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleBlock {
    pub standing: Section,
    /// How edits and builds go together.
    pub builds: Section,
}

impl Section {
    fn parse(source: &str, title: &str, rules: &str) -> Result<Section, String> {
        let section = Section { title: declared_text(source, title)?, rules: declared_list(source, rules)? };
        if section.rules.is_empty() || section.title.is_empty() {
            return Err(format!("`{rules}` or its title is empty"));
        }
        Ok(section)
    }

    /// The title, then one bullet line per rule.
    fn lines(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(self.title.clone()).chain(self.rules.iter().map(|rule| format!("- {rule}")))
    }
}

impl RuleBlock {
    /// Both sections (`ruleBlockLines()`).
    pub fn lines(&self) -> Vec<String> {
        self.standing.lines().chain(self.builds.lines()).collect()
    }

    /// `ruleBlockText()`.
    pub fn text(&self) -> String {
        self.lines().join("\n")
    }
}

/// The block of the kit at `kit_root`. An `Err` says why it cannot be read; the list is never empty or partial.
pub fn read_rule_block(kit_root: &str) -> Result<RuleBlock, String> {
    let path = jspath::join(Style::native(), &[kit_root, SOURCE[0], SOURCE[1], SOURCE[2]]);
    let source = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    parse_rule_block(&source).map_err(|error| format!("{path}: {error}"))
}

/// Reads the four declarations as plain string literals. Any other shape is an `Err`.
pub fn parse_rule_block(source: &str) -> Result<RuleBlock, String> {
    Ok(RuleBlock {
        standing: Section::parse(source, TITLE_DECLARATION, RULES_DECLARATION)?,
        builds: Section::parse(source, BUILD_TITLE_DECLARATION, BUILD_RULES_DECLARATION)?,
    })
}

fn declared_text(source: &str, declaration: &str) -> Result<String, String> {
    let mut scan = Scan::after(source, declaration)?;
    let text = scan.string()?;
    scan.expect(';')?;
    Ok(text)
}

fn declared_list(source: &str, declaration: &str) -> Result<Vec<String>, String> {
    let mut list = Scan::after(source, declaration)?;
    list.expect('[')?;
    let mut rules = Vec::new();
    loop {
        if list.take(']') {
            break;
        }
        rules.push(list.string()?);
        if !list.take(',') {
            list.expect(']')?;
            break;
        }
    }
    list.expect(';')?;
    Ok(rules)
}

/// The rules message carries the block for this start.
pub fn rules_apart(env: &Env) -> bool {
    env.get(RULES_APART_ENV) == Some("1")
}

/// The source after one declaration, read token by token.
struct Scan<'a> {
    rest: &'a str,
}

impl<'a> Scan<'a> {
    fn after(source: &'a str, declaration: &str) -> Result<Scan<'a>, String> {
        let mut found = source.match_indices(declaration).filter(|(at, _)| *at == 0 || source[..*at].ends_with('\n'));
        let (at, _) = found.next().ok_or_else(|| format!("no `{declaration}` line"))?;
        if found.next().is_some() {
            return Err(format!("`{declaration}` is declared twice"));
        }
        Ok(Scan { rest: &source[at + declaration.len()..] })
    }

    /// Past white space and comments.
    fn skip(&mut self) {
        loop {
            self.rest = self.rest.trim_start_matches(jstext::is_space);
            if let Some(comment) = self.rest.strip_prefix("//") {
                self.rest = comment.find(['\n', '\r', '\u{2028}', '\u{2029}']).map_or("", |end| &comment[end..]);
            } else if let Some(end) = self.rest.strip_prefix("/*").and_then(|comment| comment.find("*/")) {
                self.rest = &self.rest[end + 4..];
            } else {
                return;
            }
        }
    }

    fn take(&mut self, wanted: char) -> bool {
        self.skip();
        match self.rest.strip_prefix(wanted) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, wanted: char) -> Result<(), String> {
        if self.take(wanted) {
            return Ok(());
        }
        let near: String = self.rest.chars().take(40).collect();
        Err(format!("expected `{wanted}` before {near:?}"))
    }

    /// One quoted literal; a template literal is taken only without `${`.
    fn string(&mut self) -> Result<String, String> {
        self.skip();
        let mut chars = self.rest.char_indices();
        let quote = match chars.next() {
            Some((_, c @ ('\'' | '"' | '`'))) => c,
            _ => return Err(format!("not a string literal: {:?}", self.rest.chars().take(40).collect::<String>())),
        };
        let mut units: Vec<u16> = Vec::new();
        let mut buffer = [0u16; 2];
        while let Some((at, c)) = chars.next() {
            if c == quote {
                self.rest = &self.rest[at + c.len_utf8()..];
                return String::from_utf16(&units).map_err(|_| "an unpaired surrogate escape".to_string());
            }
            let read = match c {
                '\\' => escape(&mut chars)?,
                '\n' | '\r' if quote != '`' => return Err("a line break inside a literal".to_string()),
                '\r' => return Err("a carriage return inside a template literal".to_string()),
                '$' if quote == '`' && self.rest[at..].starts_with("${") => return Err("a template substitution".to_string()),
                c => u16::from_code_points(c, &mut buffer),
            };
            units.extend_from_slice(read.units());
        }
        Err("an unterminated literal".to_string())
    }
}

/// The UTF-16 units of one literal character: a `\u` escape may name half of a pair.
#[derive(Clone, Copy)]
struct Units {
    buffer: [u16; 2],
    length: usize,
}

impl Units {
    fn units(&self) -> &[u16] {
        &self.buffer[..self.length]
    }
}

trait CodePoints {
    fn from_code_points(c: char, buffer: &mut [u16; 2]) -> Units;
}

impl CodePoints for u16 {
    fn from_code_points(c: char, buffer: &mut [u16; 2]) -> Units {
        let length = c.encode_utf16(buffer).len();
        Units { buffer: *buffer, length }
    }
}

fn escape(chars: &mut std::str::CharIndices) -> Result<Units, String> {
    let (_, c) = chars.next().ok_or("an unterminated escape")?;
    let simple = match c {
        '\\' | '\'' | '"' | '`' | '$' => c,
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'u' => return unicode_escape(chars),
        other => return Err(format!("an unknown escape \\{other}")),
    };
    Ok(u16::from_code_points(simple, &mut [0; 2]))
}

fn unicode_escape(chars: &mut std::str::CharIndices) -> Result<Units, String> {
    let digits: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("a \\u escape that is not four hex digits".to_string());
    }
    let unit = u16::from_str_radix(&digits, 16).map_err(|error| error.to_string())?;
    Ok(Units { buffer: [unit, 0], length: 1 })
}

#[cfg(test)]
mod tests;
