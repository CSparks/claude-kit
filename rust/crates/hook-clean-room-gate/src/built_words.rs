//! The words of a line as its program gets them: the shell drops quotes and escapes (`fi"l"e:/a`, `fi\le:/a`), and curl
//! expands patterns of its own (`fil{e:}/a`, `[f-f]ile:/a`).

const LEAD: &str = "file:";
/// Every number of letters of the lead a reading may have spelled so far, one bit each; the last bit is a finished address.
type Spelled = u8;
const NOTHING: Spelled = 1;
const WHOLE_LEAD: Spelled = 1 << LEAD.len();
const ADDRESS: Spelled = WHOLE_LEAD << 1;

/// The line with what only the shell reads taken out: quotes, joined lines and the escapes of PowerShell and cmd.
pub fn without_quotes(command: &str) -> String {
    let joined = ["\\\r\n", "\\\n", "`\r\n", "`\n", "$'", "$\""].iter().fold(command.to_string(), |text, sign| text.replace(sign, ""));
    joined.replace(['"', '\'', '`', '^'], "")
}

/// The line with only the quotes taken out that the shell itself takes out; a quote inside other quotes stays.
pub fn as_the_shell_joins(command: &str, shell: &str) -> String {
    let mut open: Option<char> = None;
    let mut is_escaped = false;
    let mut out = String::with_capacity(command.len());
    for sign in command.chars() {
        let is_quote = matches!(sign, '"' | '\'') && !is_escaped;
        is_escaped = sign == '\\' && !is_escaped && open != Some('\'') && shell != "powershell";
        match open {
            None if is_quote => open = Some(sign),
            Some(quote) if is_quote && quote == sign => open = None,
            _ => out.push(sign),
        }
    }
    out
}

/// The words after one more character that may be any for which `is_it` answers.
fn after(spelled: Spelled, is_it: impl Fn(char) -> bool) -> Spelled {
    let lead = LEAD.chars().enumerate().filter(|(at, letter)| spelled & (1 << at) != 0 && is_it(*letter));
    let further = lead.fold(0, |next, (at, _)| next | 1 << (at + 1));
    let leads = spelled & WHOLE_LEAD != 0 && (is_it('/') || is_it('\\'));
    further | if leads { ADDRESS } else { 0 }
}

/// The character an escape stands for (`\x6c`, `\154`, `\u006c`) and the rest behind it; `None` for a plain backslash.
fn escaped(rest: &str) -> Option<(char, &str)> {
    const HEX: u32 = 16;
    const OCTAL: u32 = 8;
    let (digits, base, longest) = match rest.chars().next()? {
        'x' => (&rest[1..], HEX, 2),
        'u' => (&rest[1..], HEX, 4),
        'U' => (&rest[1..], HEX, 8),
        _ => (rest, OCTAL, 3),
    };
    let end = digits.chars().take(longest).take_while(|c| c.is_digit(base)).count();
    let code = u32::from_str_radix(&digits[..end], base).ok()?;
    Some((char::from_u32(code)?, &digits[end..]))
}

/// What `text` makes of the readings so far.
fn read(mut text: &str, mut spelled: Spelled) -> Spelled {
    let mut finished = 0;
    while let Some(sign) = text.chars().next().filter(|_| spelled != 0) {
        let rest = &text[sign.len_utf8()..];
        (spelled, text) = match sign {
            '{' => {
                let (inside, rest) = rest.split_once('}').unwrap_or((rest, ""));
                (inside.split(',').fold(0, |all, one| all | read(one, spelled)), rest)
            }
            '[' => {
                let (inside, rest) = rest.split_once(']').unwrap_or((rest, ""));
                let mut ends = inside.chars();
                let from = ends.next().unwrap_or(' ').to_ascii_lowercase();
                let to = ends.nth(1).map_or(from, |to| to.to_ascii_lowercase());
                (after(spelled, |c| (from..=to).contains(&c)), rest)
            }
            '\\' => match escaped(rest) {
                Some((is, rest)) => (after(spelled, |c| c == is.to_ascii_lowercase()), rest),
                None => (spelled | after(spelled, |c| c == '\\') & ADDRESS, rest),
            },
            _ => (after(spelled, |c| c == sign.to_ascii_lowercase()), rest),
        };
        finished |= spelled & (ADDRESS | WHOLE_LEAD);
    }
    spelled | finished
}

/// Whether some reading of `word` is an address of a file that leads somewhere, by a slash or by letters behind `%`.
pub fn may_be_a_file_address(word: &str) -> bool {
    let spelled = read(word, NOTHING);
    spelled & ADDRESS != 0 || (spelled & WHOLE_LEAD != 0 && word.contains('%'))
}
