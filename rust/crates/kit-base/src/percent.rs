//! Text with `%20` escapes, as addresses hold it.

fn hex(byte: Option<&u8>) -> Option<u8> {
    byte.and_then(|byte| char::from(*byte).to_digit(16)).and_then(|digit| u8::try_from(digit).ok())
}

/// `text` with each escape as the byte it stands for; None when an escape is broken or the bytes are no UTF-8.
pub fn unescaped(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while let Some(byte) = bytes.get(at) {
        if *byte == b'%' {
            out.push(hex(bytes.get(at + 1))? << 4 | hex(bytes.get(at + 2))?);
            at += "%20".len();
        } else {
            out.push(*byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::unescaped;

    #[test]
    fn an_escape_is_its_byte_and_a_broken_one_is_no_text() {
        for (text, plain) in [("a%20b", "a b"), ("%C3%a9", "é"), ("é/%2e%2E", "é/.."), ("", "")] {
            assert_eq!(unescaped(text).as_deref(), Some(plain));
        }
        for text in ["%", "%4", "%zz", "%+1", "%ff"] {
            assert_eq!(unescaped(text), None, "{text}");
        }
    }
}
