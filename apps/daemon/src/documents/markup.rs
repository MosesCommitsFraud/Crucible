//! The parts of an XML file one after the other, as far as the text of a document needs them.

pub enum Part<'a> {
    /// A tag that opens. One that closes at once is followed by its [`Part::Close`].
    Open(Tag<'a>),
    /// By its name without a prefix.
    Close(&'a str),
    Text(String),
}

#[derive(Clone, Copy)]
pub struct Tag<'a> {
    pub name: &'a str,
    rest: &'a str,
}

impl Tag<'_> {
    /// The value of an attribute, by its name without a prefix.
    pub fn get(&self, name: &str) -> Option<String> {
        self.all().find(|it| local(it.0) == name).map(|it| plain(it.1))
    }

    /// The same for one that has a prefix, which tells it from another one.
    pub fn prefixed(&self, name: &str) -> Option<String> {
        self.all().find(|it| it.0.split_once(':').is_some_and(|it| it.1 == name)).map(|it| plain(it.1))
    }

    fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        let mut rest = self.rest;
        std::iter::from_fn(move || {
            let (key, after) = rest.split_once('=')?;
            let after = after.trim_start();
            let quote = after.chars().next().filter(|it| matches!(it, '"' | '\''))?;
            let (value, more) = after[1..].split_once(quote)?;
            rest = more;
            Some((key.trim(), value))
        })
    }
}

pub struct Parts<'a> {
    rest: &'a str,
    closes: Option<&'a str>,
}

pub fn parts(text: &str) -> Parts<'_> {
    Parts { rest: text, closes: None }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;

    fn next(&mut self) -> Option<Part<'a>> {
        if let Some(name) = self.closes.take() {
            return Some(Part::Close(name));
        }
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let Some(inside) = self.rest.strip_prefix('<') else {
                let (text, rest) = self.rest.split_at(self.rest.find('<').unwrap_or(self.rest.len()));
                self.rest = rest;
                return Some(Part::Text(plain(text)));
            };
            if let Some(text) = inside.strip_prefix("![CDATA[") {
                let (text, rest) = text.split_once("]]>").unwrap_or((text, ""));
                self.rest = rest;
                return Some(Part::Text(text.to_owned()));
            }
            let skipped =
                [("!--", "-->"), ("?", "?>"), ("!", ">")].into_iter().find(|it| inside.starts_with(it.0));
            if let Some((_, end)) = skipped {
                self.rest = inside.split_once(end)?.1;
                continue;
            }
            let end = end_of(inside)?;
            let tag = &inside[..end];
            self.rest = &inside[end + 1..];
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Part::Close(local(name.trim())));
            }
            let (tag, closes) = tag.strip_suffix('/').map_or((tag, false), |it| (it, true));
            let (name, rest) = tag.split_at(tag.find(char::is_whitespace).unwrap_or(tag.len()));
            let name = local(name);
            self.closes = closes.then_some(name);
            return Some(Part::Open(Tag { name, rest }));
        }
    }
}

/// Where a tag ends. A value may have the same sign in it.
fn end_of(inside: &str) -> Option<usize> {
    let mut quote = None;
    inside.char_indices().find_map(|(at, it)| {
        match quote {
            Some(open) if it == open => quote = None,
            Some(_) => {}
            None if it == '>' => return Some(at),
            None if matches!(it, '"' | '\'') => quote = Some(it),
            None => {}
        }
        None
    })
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |it| it.1)
}

/// Without the names that stand for signs.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        plain.push_str(before);
        // Such a name is short. Anything else is an `&` that should not be there.
        let end = after.char_indices().take(10).find(|it| it.1 == ';').map(|it| it.0);
        let sign = end.and_then(|end| sign(&after[..end]));
        plain.push(sign.unwrap_or('&'));
        rest = if sign.is_some() { &after[end.map_or(0, |it| it + 1)..] } else { after };
    }
    plain.push_str(rest);
    plain
}

fn sign(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_in_parts() {
        let text = "<?xml version='1.0'?><!-- <x> --><w:a b:c=\"1 &gt; 0\" d='>'>x &amp; &#228;&#x41; & y<b/><![CDATA[<z>]]></w:a>";
        let said: Vec<String> = parts(text)
            .map(|it| match it {
                Part::Open(tag) => format!("+{} {:?} {:?}", tag.name, tag.get("c"), tag.get("d")),
                Part::Close(name) => format!("-{name}"),
                Part::Text(text) => text,
            })
            .collect();
        assert_eq!(said, ["+a Some(\"1 > 0\") Some(\">\")", "x & äA & y", "+b None None", "-b", "<z>", "-a"]);
    }

    #[test]
    fn what_is_cut_off_ends_there() {
        for text in ["<a", "<a b='", "<!-- x", "<a b", "&", "<"] {
            assert!(parts(text).count() <= 1, "{text}");
        }
    }
}
