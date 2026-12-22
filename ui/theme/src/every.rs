//! All icons of the set by their names, for a picture that the user chooses. What the interface draws itself is in
//! [`crate::lucide`].

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use rune::Icon;

/// A name and its shapes in each line. After `=` stands the present name of an icon that was once called so.
const SET: &str = include_str!("../assets/lucide.txt");

static MADE: Mutex<BTreeMap<&str, &Icon>> = Mutex::new(BTreeMap::new());

fn lines() -> impl Iterator<Item = (&'static str, &'static str)> {
    SET.lines().filter_map(|it| it.split_once('\t'))
}

/// Those whose name has `sought` in it, in the order of their names.
pub fn icons_with(sought: &str) -> impl Iterator<Item = &'static str> {
    lines().filter(move |it| !it.1.starts_with('=') && it.0.contains(sought)).map(|it| it.0)
}

/// Kept from its first use on, as an icon lives as long as the app.
pub fn icon_named(name: &str) -> Option<&'static Icon> {
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(icon) = made.get(name) {
        return Some(icon);
    }
    let of = |name: &str| lines().find(|it| it.0 == name);
    let found = of(name)?;
    let (name, shapes) = match found.1.strip_prefix('=') {
        Some(now) => (found.0, of(now)?.1),
        None => found,
    };
    let body = format!(
        r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{shapes}</g>"#
    );
    let icon =
        Icon { name: Box::leak(format!("all-{name}").into()), view: 24.0, body: Box::leak(body.into()) };
    let icon: &'static Icon = Box::leak(Box::new(icon));
    made.insert(name, icon);
    Some(icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_found_by_its_names() {
        let folder = icon_named("folder-code").unwrap();
        assert!(std::ptr::eq(folder, icon_named("folder-code").unwrap()));
        assert!(folder.body.contains("<path"));
        assert_eq!(icon_named("code-2").unwrap().body, icon_named("code-xml").unwrap().body);
        assert!(icon_named("no-such-icon").is_none());
        assert!(icons_with("folder").count() > 20);
        assert!(icons_with("").all(|it| icon_named(it).is_some()));
    }
}
