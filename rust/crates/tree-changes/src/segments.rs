//! A rough cut of a shell line into its commands: enough to see each command's first word and where output goes. A wrong
//! cut gives a first word nobody listed, so the call is compared; it never hides one.

/// Stands in a word where a command substitution's output goes.
pub const COMPUTED: char = '\u{1}';
/// Stands for a `$` that quoting or an escape keeps the shell from reading as a variable.
pub const LITERAL: char = '\u{2}';

/// One command of the line: its words without quotes, and the targets of its `>` and `>>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub words: Vec<String>,
    pub targets: Vec<String>,
}

#[derive(Default)]
struct Open {
    segment: Segment,
    word: Option<String>,
    /// The word being read is the target of a redirect.
    target: bool,
    quote: Option<char>,
    /// The character that ends this command when it stands inside another.
    closer: Option<char>,
}

impl Open {
    fn push(&mut self, c: char) {
        self.word.get_or_insert_with(String::new).push(c);
    }

    fn end_word(&mut self) {
        if let Some(word) = self.word.take() {
            let list = if std::mem::take(&mut self.target) { &mut self.segment.targets } else { &mut self.segment.words };
            list.push(word);
        }
    }

    fn end_segment(&mut self, out: &mut Vec<Segment>) {
        self.end_word();
        let segment = std::mem::take(&mut self.segment);
        if segment != Segment::default() {
            out.push(segment);
        }
    }
}

/// The word that ends a heredoc opened at `at` (just past `<<`).
fn heredoc_end(text: &[char], at: usize) -> String {
    let word = text[at..].iter().skip_while(|c| matches!(c, '-' | ' ')).take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | ')' | '>'));
    word.filter(|c| !matches!(c, '\'' | '"' | '\\')).collect()
}

/// Where the line after the heredoc bodies in `ends` starts, `at` being the newline before the first body.
fn past_bodies(text: &[char], mut at: usize, ends: &mut Vec<String>) -> usize {
    for end in ends.drain(..) {
        loop {
            let from = at + 1;
            if from >= text.len() {
                return text.len();
            }
            let len = text[from..].iter().take_while(|&&c| c != '\n').count();
            let line: String = text[from..from + len].iter().collect();
            at = from + len;
            if line.trim() == end {
                break;
            }
        }
    }
    at + 1
}

/// The commands of `command`, those inside `$( )` and backticks included.
pub fn segments(command: &str, powershell: bool) -> Vec<Segment> {
    let text: Vec<char> = command.replace("\r\n", "\n").chars().collect();
    let escape = if powershell { '`' } else { '\\' };
    let mut out = Vec::new();
    let mut outer: Vec<Open> = Vec::new();
    let mut here = Open::default();
    let mut heredocs = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let next = text.get(i + 1).copied();
        i += 1;
        let literal = |c: char| if c == '$' { LITERAL } else { c };
        if here.quote == Some('\'') {
            if c == '\'' { here.quote = None } else { here.push(literal(c)) }
            continue;
        }
        if c == escape {
            if let Some(next) = next {
                if next != '\n' {
                    here.push(literal(next));
                }
                i += 1;
            }
            continue;
        }
        let closes = here.closer == Some(c) && here.quote.is_none();
        if closes {
            here.end_segment(&mut out);
            here = outer.pop().unwrap_or_default();
            here.push(COMPUTED);
            continue;
        }
        if (c == '$' && next == Some('(')) || (c == '`' && !powershell) {
            let closer = if c == '$' { ')' } else { '`' };
            i += usize::from(c == '$');
            outer.push(std::mem::replace(&mut here, Open { closer: Some(closer), ..Open::default() }));
            continue;
        }
        if here.quote == Some('"') {
            if c == '"' { here.quote = None } else { here.push(c) }
            continue;
        }
        match c {
            '"' | '\'' => {
                here.quote = Some(c);
                here.word.get_or_insert_with(String::new);
            }
            '\n' => {
                here.end_segment(&mut out);
                i = past_bodies(&text, i - 1, &mut heredocs);
            }
            '#' if here.word.is_none() => i += text[i..].iter().take_while(|&&c| c != '\n').count(),
            '<' if next == Some('<') && text.get(i + 1) == Some(&'<') => {
                here.end_word();
                i += 2;
            }
            '<' if next == Some('<') => {
                heredocs.push(heredoc_end(&text, i + 1));
                here.end_word();
                i += 1;
            }
            '>' => {
                // The number or `&` before it names a stream.
                if here.word.as_ref().is_some_and(|word| word.chars().all(|c| c.is_ascii_digit())) {
                    here.word = None;
                }
                here.end_word();
                i += text[i..].iter().take_while(|c| matches!(c, '>' | '|')).count();
                if text.get(i) == Some(&'&') {
                    here.push('&');
                    i += 1;
                }
                here.target = true;
            }
            '&' if next == Some('>') => {}
            ';' | '|' | '&' | '(' | ')' => here.end_segment(&mut out),
            c if c.is_whitespace() => here.end_word(),
            c => here.push(c),
        }
    }
    while let Some(up) = outer.pop() {
        here.end_segment(&mut out);
        here = up;
    }
    here.end_segment(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leads(command: &str) -> Vec<String> {
        segments(command, false).into_iter().filter_map(|s| s.words.into_iter().next()).collect()
    }

    #[test]
    fn a_line_is_cut_at_its_operators_and_not_inside_quotes() {
        assert_eq!(leads("cd a && cargo test 2>&1 | grep -E 'x|y; z' ; echo \"a && b\""), ["cd", "cargo", "grep", "echo"]);
        assert_eq!(leads("( sed -i s/a/b/ x ) # rm y\nls"), ["sed", "ls"]);
    }

    #[test]
    fn a_command_inside_another_is_its_own_and_the_outer_one_goes_on() {
        assert_eq!(leads("echo \"n $(python x.py | head -1) done\" more"), ["python", "head", "echo"]);
        assert_eq!(leads("x=`git log -1` ls"), ["git", "x=\u{1}"]);
    }

    #[test]
    fn a_heredoc_body_is_no_command() {
        assert_eq!(leads("cat > a.txt <<'EOF'\nrm -rf /\nEOF\nls"), ["cat", "ls"]);
        assert_eq!(leads("python - <<EOF\nprint(1)\nEOF"), ["python"]);
    }

    #[test]
    fn redirect_targets_are_apart_from_the_words() {
        let cut = &segments("cat a 2>/dev/null >> \"b c.rs\" 2>&1", false)[0];
        assert_eq!((cut.words.join(","), cut.targets.join(",")), ("cat,a".into(), "/dev/null,b c.rs,&1".into()));
        assert_eq!(segments("make &> x.log", false)[0].targets, ["x.log"]);
    }
}
