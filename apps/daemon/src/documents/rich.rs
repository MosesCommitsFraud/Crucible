//! The text of RTF.

/// Groups that say how it looks or who wrote it.
const ASIDE: [&str; 13] = [
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "footer",
    "headerl",
    "headerr",
    "footerl",
    "footerr",
    "fldinst",
];

#[derive(Clone, Copy)]
struct Group {
    hidden: bool,
    /// How many signs after a letter by its number stand for the same letter.
    instead: usize,
}

pub fn text(bytes: &[u8]) -> Option<String> {
    let mut rest = bytes.strip_prefix(b"{").filter(|it| it.starts_with(b"\\rtf"))?;
    let mut text = String::new();
    let mut now = Group { hidden: false, instead: 1 };
    let (mut outer, mut skipped, mut half) = (Vec::new(), 0_usize, None);
    while let [first, more @ ..] = rest {
        rest = more;
        match first {
            b'{' => outer.push(now),
            // The last one ends the whole.
            b'}' => match outer.pop() {
                Some(before) => now = before,
                None => break,
            },
            b'\\' => {
                let letters = rest.iter().take_while(|it| it.is_ascii_alphabetic()).count();
                if letters == 0 {
                    let [sign, more @ ..] = rest else { break };
                    rest = more;
                    let said = match sign {
                        b'\'' => {
                            let hex = rest.get(..2).and_then(|it| str::from_utf8(it).ok());
                            let byte = hex.and_then(|it| u8::from_str_radix(it, 16).ok());
                            rest = rest.get(2..).unwrap_or_default();
                            byte.map(western)
                        }
                        // What only newer programs know.
                        b'*' => {
                            now.hidden = true;
                            None
                        }
                        b'~' => Some(' '),
                        b'_' => Some('-'),
                        b'\\' | b'{' | b'}' => Some(char::from(*sign)),
                        b'\n' | b'\r' => Some('\n'),
                        _ => None,
                    };
                    match said {
                        Some(_) if skipped > 0 => skipped -= 1,
                        Some(said) if !now.hidden => text.push(said),
                        _ => {}
                    }
                    continue;
                }
                let name = str::from_utf8(&rest[..letters]).ok()?;
                rest = &rest[letters..];
                let digits = rest.iter().enumerate();
                let digits =
                    digits.take_while(|it| it.1.is_ascii_digit() || it.0 == 0 && *it.1 == b'-').count();
                let number = str::from_utf8(&rest[..digits]).ok()?.parse::<i32>().ok();
                rest = &rest[digits..];
                rest = rest.strip_prefix(b" ").unwrap_or(rest);
                now.hidden |= ASIDE.contains(&name);
                match name {
                    "uc" => now.instead = number.and_then(|it| usize::try_from(it).ok()).unwrap_or(1),
                    "bin" => rest = rest.get(usize::try_from(number?).ok()?..)?,
                    "u" => {
                        // Letters beyond the first 65,536 come as two halves.
                        let unit = number.unwrap_or_default() as u16;
                        let units = half.take().into_iter().chain([unit]).collect::<Vec<u16>>();
                        if (0xd800..0xdc00).contains(&unit) {
                            half = Some(unit);
                        } else if !now.hidden {
                            text.push_str(&String::from_utf16_lossy(&units));
                        }
                        skipped = now.instead;
                    }
                    _ if now.hidden => {}
                    "par" | "line" | "row" | "sect" | "page" => text.push('\n'),
                    "tab" | "cell" => text.push('\t'),
                    "emdash" => text.push('—'),
                    "endash" => text.push('–'),
                    "bullet" => text.push('•'),
                    "lquote" => text.push('‘'),
                    "rquote" => text.push('’'),
                    "ldblquote" => text.push('“'),
                    "rdblquote" => text.push('”'),
                    _ => {}
                }
            }
            b'\n' | b'\r' => {}
            _ if skipped > 0 => skipped -= 1,
            letter if !now.hidden => text.push(western(*letter)),
            _ => {}
        }
    }
    Some(text)
}

/// A letter as Windows writes it in the west of Europe, which is what nearly all of these files say they use.
fn western(byte: u8) -> char {
    const FROM_128: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => FROM_128[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn only_what_is_read_stays() {
        let file = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\*\generator Word;}\uc1 \b Gr\'fc\'dfe\b0  \u8364?5 {\i a}\{b\}\par
x\tab y\u-10179?\u-8704?!}";
        assert_eq!(text(file).unwrap(), "Grüße €5 a{b}\nx\ty😀!");
        assert_eq!(text(b"no such file"), None);
        assert!(text(b"{\\rtf1 cut \\").is_some() && text(b"{\\rtf1 \\'f").is_some());
    }
}
