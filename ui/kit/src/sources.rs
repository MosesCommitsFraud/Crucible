//! The images that a text in Markdown names.

/// Where the images of a text are, in their order.
pub fn image_sources(said: &str) -> impl Iterator<Item = &str> {
    said.match_indices("](").filter_map(|(at, _)| {
        let open = said[..at].rfind('[')?;
        let rest = &said[at + 2..];
        let end = match rest.strip_prefix('<') {
            Some(rest) => return said[..open].ends_with('!').then(|| rest.split('>').next()).flatten(),
            None => rest.find(|it: char| it == ')' || it.is_whitespace())?,
        };
        said[..open].ends_with('!').then_some(&rest[..end])
    })
}

#[cfg(test)]
mod tests {
    use super::image_sources;

    #[test]
    fn only_images_are_found() {
        let said = "See [a](a.png), ![b](out/b.png), ![c c](<c c.png>) and ![](d.png \"D\").";
        assert_eq!(image_sources(said).collect::<Vec<_>>(), ["out/b.png", "c c.png", "d.png"]);
    }
}
