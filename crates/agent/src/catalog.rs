//! Which version of each agent Crucible was last checked with. The agents update themselves, so another one may
//! be installed. That never stops anyone, but helps to understand it when something does not work.

use std::cmp::Ordering;

use crucible_proto::{Account, Unchecked};

/// Change an entry only after the recorded sessions and a real one worked with that version.
const CHECKED: [(&str, &str); 3] = [("claude", "2.1.330"), ("codex", "0.171.0"), ("opencode", "1.19.6")];

/// The version that was checked instead, if another one is installed.
pub fn unchecked(account: &Account) -> Option<Unchecked> {
    let checked = CHECKED.iter().find(|it| it.0 == account.provider)?.1;
    let order = numbers(account.version.as_deref()?)?.cmp(&numbers(checked)?);
    (order != Ordering::Equal)
        .then(|| Unchecked { checked: checked.into(), newer: order == Ordering::Greater })
}

/// Nothing if it is not written like a version. What follows the numbers, such as `-beta.1`, does not count.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let plain = version.split(['-', '+']).next()?;
    let mut parts = plain.split('.').map(|it| it.parse().ok());
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Provider;
    use crate::scripted::Scripted;

    #[test]
    fn only_other_versions_than_the_checked_one_are_told() {
        let newer = |provider: &str, version: &str| {
            let (provider, version) = (provider.into(), Some(version.into()));
            unchecked(&Account { provider, version, ..Scripted.account() }).map(|it| it.newer)
        };
        let [major, minor, patch] = numbers(CHECKED[0].1).unwrap_or_default();
        assert_eq!(newer("claude", CHECKED[0].1), None);
        assert_eq!(newer("claude", &format!("{major}.{minor}.{}", patch + 1)), Some(true));
        // By number and not by letter.
        assert_eq!(newer("claude", &format!("{major}.{}.0", minor + 10)), Some(true));
        assert_eq!(newer("claude", "0.99.999-beta.1"), Some(false));
        assert_eq!(newer("claude", "unknown"), None);
        assert_eq!(newer("scripted", "1.0.0"), None);
        assert!(CHECKED.iter().all(|it| numbers(it.1).is_some()));
    }
}
