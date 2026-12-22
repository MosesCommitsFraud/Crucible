//! What is written into the address bar: an address, or words to search the web for. After DevBench, see
//! THIRD_PARTY_NOTICES.md.

/// Schemes without a host behind them that a page may still have.
const PAGES: [&str; 3] = ["about", "data", "blob"];

/// The address to go to, or a search for the words with `%s` in `search`. `None` for one that no browser tab can show, such as `mailto:`.
pub fn resolve(written: &str, search: &str) -> Option<String> {
    let written = written.trim();
    let scheme = scheme(written);
    // A script someone was talked into pasting would run as the page.
    if scheme.as_deref() == Some("javascript") {
        return None;
    }
    if scheme
        .as_ref()
        .is_some_and(|it| written[it.len()..].starts_with("://") || PAGES.contains(&it.as_str()))
    {
        return Some(written.to_owned());
    }
    if !written.contains(char::is_whitespace) {
        let authority = written.split(['/', '?', '#']).next().unwrap_or_default();
        let place = authority.rsplit_once('@').map_or(authority, |it| it.1);
        let (host, port) = match place.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.bytes().all(|it| it.is_ascii_digit()) => {
                (host, true)
            }
            _ => (place, false),
        };
        if scheme.is_some() && !port {
            return None;
        }
        if port && !host.is_empty() || is_host(host) {
            return Some(written.to_owned());
        }
    }
    Some(fill(search, written))
}

/// The address of a file on the computer of the browser.
pub fn file_address(path: &str) -> String {
    let encode = |path: &str| encoded(path, b"-_.~/:");
    if path.starts_with('/') {
        return format!("file://{}", encode(path));
    }
    let path = path.replace('\\', "/");
    match path.strip_prefix("//") {
        Some(share) => format!("file://{}", encode(share)),
        None => format!("file:///{}", encode(&path)),
    }
}

/// What stands before the first colon, if it can be a scheme.
fn scheme(written: &str) -> Option<String> {
    let (name, _) = written.split_once(':')?;
    let fits = |it: u8| it.is_ascii_alphanumeric() || b"+.-".contains(&it);
    let is = name.bytes().next()?.is_ascii_alphabetic() && name.bytes().all(fits);
    is.then(|| name.to_ascii_lowercase())
}

fn is_host(host: &str) -> bool {
    let bracketed = host.starts_with('[') && host.ends_with(']');
    let named = host.strip_suffix('.').unwrap_or(host);
    let dotted = named.contains('.') && named.split('.').all(|it| !it.is_empty());
    host.eq_ignore_ascii_case("localhost") || bracketed || dotted
}

/// Puts words into the address of a search, as `encodeURIComponent` writes them.
fn fill(search: &str, words: &str) -> String {
    search.replace("%s", &encoded(words, b"-_.!~*'()"))
}

/// Everything but letters, digits and what is in `plain`, as numbers.
fn encoded(words: &str, plain: &[u8]) -> String {
    let mut written = String::with_capacity(words.len());
    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || plain.contains(&byte) {
            written.push(char::from(byte));
        } else {
            written.push_str(&format!("%{byte:02X}"));
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUCKDUCKGO: &str = "https://duckduckgo.com/?q=%s";

    #[test]
    fn a_file_has_an_address() {
        assert_eq!(file_address("/srv/a b/x#1.html"), "file:///srv/a%20b/x%231.html");
        assert_eq!(file_address(r"C:\a\b.pdf"), "file:///C:/a/b.pdf");
        assert_eq!(file_address(r"\\box\a.html"), "file://box/a.html");
    }

    #[test]
    fn addresses_are_told_from_words_to_search_for() {
        let go = |written: &str| resolve(written, DUCKDUCKGO);
        let same = [
            "localhost",
            "localhost:3000/a?b=c",
            "127.0.0.1:8080",
            "[::1]:3000",
            "example.com",
            "https://example.com/?q=a b",
            "me@example.com:80",
            "box:3000",
            "https://example.com/",
            "about:blank",
            "data:text/html,<b>a</b>",
        ];
        for it in same {
            assert_eq!(go(it).as_deref(), Some(it));
        }
        assert_eq!(go("  rust  book ").as_deref(), Some("https://duckduckgo.com/?q=rust%20%20book"));
        assert_eq!(go("rust").as_deref(), Some("https://duckduckgo.com/?q=rust"));
        assert_eq!(go("what is a.b").as_deref(), Some("https://duckduckgo.com/?q=what%20is%20a.b"));
        assert_eq!(go("ä&b").as_deref(), Some("https://duckduckgo.com/?q=%C3%A4%26b"));
        for it in ["mailto:me@example.com", "javascript:alert(1)", "javascript://%0aalert(1)", "tel:123x"] {
            assert_eq!(go(it), None, "{it}");
        }
    }
}
