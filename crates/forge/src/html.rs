//! Texts that a server keeps as a page, as the text a window shows.

/// Only what texts of people have in them: paragraphs, lists, links, bold words and code.
pub fn plain(page: &str) -> String {
    let mut said = String::with_capacity(page.len());
    let mut links = Vec::new();
    let mut rest = page;
    while let Some(at) = rest.find('<') {
        said.push_str(&signs(&rest[..at]));
        let after = &rest[at + 1..];
        let Some(end) = after.find('>') else {
            said.push_str(&signs(&rest[at..]));
            rest = "";
            break;
        };
        let (tag, closes) = match after[..end].strip_prefix('/') {
            Some(tag) => (tag, true),
            None => (&after[..end], false),
        };
        let name = tag.split([' ', '/', '\n']).next().unwrap_or_default().to_ascii_lowercase();
        rest = &after[end + 1..];
        match (name.as_str(), closes) {
            ("br", _) => said.push('\n'),
            ("p" | "div" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "pre" | "tr" | "blockquote", _) => {
                ends(&mut said)
            }
            ("li", false) => {
                ends(&mut said);
                said.push_str("- ");
            }
            ("b" | "strong", _) => said.push_str("**"),
            ("code", _) => said.push('`'),
            ("a", false) => {
                let link = attribute(tag, "href").filter(|it| it.starts_with("http"));
                links.push((said.len(), link));
            }
            ("a", true) => {
                if let Some((start, Some(link))) = links.pop()
                    && said[start..] != link
                {
                    said.insert(start, '[');
                    said.push_str(&format!("]({link})"));
                }
            }
            ("style" | "script", false) => {
                let end = rest.find("</").unwrap_or(rest.len());
                rest = &rest[end..];
            }
            _ => {}
        }
    }
    said.push_str(&signs(rest));
    let lines: Vec<&str> = said.lines().map(str::trim_end).collect();
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    text.trim().to_owned()
}

/// A new line, unless there is one.
fn ends(said: &mut String) {
    if !said.is_empty() && !said.ends_with('\n') {
        said.push('\n');
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let value = tag.split_once(&format!("{name}=\""))?.1;
    Some(signs(value.split('"').next()?))
}

/// The signs that a page writes as words.
fn signs(said: &str) -> String {
    let mut text = String::with_capacity(said.len());
    let mut rest = said;
    while let Some(at) = rest.find('&') {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|it| it == b';');
        let sign = end.and_then(|end| Some((sign(&rest[1..end])?, end + 1)));
        let (sign, length) = sign.unwrap_or(('&', 1));
        text.push(sign);
        rest = &rest[length..];
    }
    text.push_str(rest);
    text
}

fn sign(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(number) => u32::from_str_radix(number, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(number)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_read_as_a_text() {
        let page = "<div>It <b>crashes</b> &amp; burns&nbsp;&#8230;</div><div><br></div><ul><li>one</li><li>two \
                    <a href=\"https://a.b/?x=1&amp;y=2\">here</a></li></ul><p><a href=\"https://a.b\">https://a.b</a></p>";
        assert_eq!(
            plain(page),
            "It **crashes** & burns …\n\n- one\n- two [here](https://a.b/?x=1&y=2)\nhttps://a.b"
        );
        assert_eq!(plain("a < b & c &unknown; &"), "a < b & c &unknown; &");
        assert_eq!(plain("<style>p { color: red }</style>Text"), "Text");
        assert_eq!(plain(""), "");
        // Cut within a sign of more than one byte.
        assert_eq!(plain("&äöüäöüä"), "&äöüäöüä");
    }
}
