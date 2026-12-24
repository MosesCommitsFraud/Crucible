/// Without the signs of Markdown. A link keeps its address.
pub fn plain(said: &str) -> String {
    let mut all = String::new();
    let mut rest = said;
    while let Some((before, (name, address, after))) = rest.split_once('[').and_then(|(before, it)| {
        let (name, it) = it.split_once("](")?;
        let (address, after) = it.split_once(')')?;
        Some((before, (name, address, after)))
    }) {
        all += before;
        all += &format!("{name} ({address})");
        rest = after;
    }
    (all + rest).replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn links_keep_their_address() {
        assert_eq!(
            plain("see [`x`](https://x.org), `a` and [y](https://y.org)."),
            "see x (https://x.org), a and y (https://y.org)."
        );
        assert_eq!(plain("a [b] c"), "a [b] c");
    }
}
