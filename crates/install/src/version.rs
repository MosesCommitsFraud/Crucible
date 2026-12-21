//! Which of two versions is newer.

use std::cmp::Ordering;

/// Whether the first is newer than the second. Not if either is not written like a version.
pub fn newer(one: &str, other: &str) -> bool {
    let (Some((one, what)), Some((other, than))) = (split(one), split(other)) else { return false };
    let order = one.cmp(&other).then_with(|| match (what, than) {
        // Muse Code counts builds of a version like this, and does not always name them.
        (what, than) if what.starts_with('R') && than.starts_with('R') => numbers(what).cmp(&numbers(than)),
        (what, than) if what.starts_with('R') || than.starts_with('R') => Ordering::Equal,
        // What still leads to a version comes before it.
        ("", "") => Ordering::Equal,
        ("", _) => Ordering::Greater,
        (_, "") => Ordering::Less,
        (what, than) => numbers(what).cmp(&numbers(than)),
    });
    order == Ordering::Greater
}

fn split(version: &str) -> Option<([u64; 3], &str)> {
    let version = version.trim().trim_start_matches('v').split('+').next()?;
    let (plain, more) = version.split_once('-').unwrap_or((version, ""));
    let mut parts = plain.split('.').map(|it| it.parse().ok());
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((all, more))
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(|it: char| !it.is_ascii_digit()).filter_map(|it| it.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        for (one, other) in [
            ("2.10.0", "2.9.9"),
            ("v1.0.1", "1.0.0"),
            ("1.0.0", "1.0.0-beta.3"),
            ("1.0.0-beta.10", "1.0.0-beta.9"),
            ("1.2.3-R12.1", "1.2.3-R9"),
        ] {
            assert!(newer(one, other) && !newer(other, one), "{one} {other}");
        }
        for (one, other) in
            [("1.0.0", "1.0.0"), ("1.0.0+a", "1.0.0"), ("1.2.3-R2", "1.2.3"), ("latest", "1.0.0")]
        {
            assert!(!newer(one, other) && !newer(other, one), "{one} {other}");
        }
    }
}
