//! The images that a text in Markdown names.

/// Where the images of a text are, in their order.
pub fn image_sources(said: &str) -> impl Iterator<Item = &str> {
    said.match_indices("![").filter_map(|(at, _)| {
        let name = &said[at + 2..];
        let rest = name[closes(name, ['[', ']'])? + 1..].strip_prefix('(')?;
        if let Some(rest) = rest.strip_prefix('<') {
            return rest.split('>').next();
        }
        let word = &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())];
        match closes(word, ['(', ')']) {
            Some(end) => Some(&word[..end]),
            // A title comes after it.
            None => (word.len() < rest.len()).then_some(word),
        }
    })
}

/// Where the bracket closes that a text stands in. Others within it come in pairs.
fn closes(text: &str, [open, close]: [char; 2]) -> Option<usize> {
    let (mut within, mut before) = (0, ' ');
    for (at, letter) in text.char_indices() {
        match letter {
            _ if before == '\\' => {
                before = ' ';
                continue;
            }
            // Nothing goes on after an empty line.
            '\n' if before == '\n' => return None,
            _ if letter == open => within += 1,
            _ if letter == close && within == 0 => return Some(at),
            _ if letter == close => within -= 1,
            _ => {}
        }
        before = letter;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::image_sources;

    #[test]
    fn only_images_are_found() {
        let said = "See [a](a.png), ![b](out/b.png), ![c c](<c c.png>) and ![](d.png \"D\").";
        assert_eq!(image_sources(said).collect::<Vec<_>>(), ["out/b.png", "c c.png", "d.png"]);
    }

    #[test]
    fn brackets_may_stand_in_brackets() {
        let said = "![x](out/image(1).png) [![a [b] c](d.png)](e) ![f] (g.png) ![h\n\n](i.png)";
        assert_eq!(image_sources(said).collect::<Vec<_>>(), ["out/image(1).png", "d.png"]);
    }
}
