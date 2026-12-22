//! What pages are recognised by, for as long as Crucible runs. After T3 Code, see THIRD_PARTY_NOTICES.md.

use std::collections::HashMap;

use crucible_proto::BrowserIcon;
use rune::Pixels;

use super::visits::host;
use crate::app::App;
use crate::vms::Home;

/// Wide and high, as the computer of the browser draws them.
const SIDE: u32 = 32;
/// Of more sites than anyone looks at.
const MOST: usize = 500;

/// By computer and site, because `localhost` is another one on each.
pub type Icons = HashMap<(Home, String), Pixels>;

/// Its scheme and place.
fn site(url: &str) -> Option<String> {
    let scheme = url.split_once("://")?.0;
    Some(format!("{scheme}://{}", host(url)))
}

/// The site and the picture, unless that is none.
pub(super) fn read(icon: &BrowserIcon) -> Option<(String, Pixels)> {
    let picture = image::load_from_memory_with_format(&icon.picture.0, image::ImageFormat::Png).ok()?;
    let picture = picture.to_rgba8();
    let site = site(&icon.page)?;
    (picture.dimensions() == (SIDE, SIDE)).then(|| (site, Pixels::from_rgba(SIDE, SIDE, picture.into_raw())))
}

impl App {
    /// Of the site at `url` on the computer whose browser is shown.
    pub fn page_icon(&self, url: &str) -> Option<&Pixels> {
        let home = self.browser.place.as_ref()?.0.clone();
        self.browser.icons.get(&(home, site(url)?))
    }

    pub(super) fn keep_icon(&mut self, (site, picture): (String, Pixels)) {
        let Some((home, _)) = &self.browser.place else { return };
        let (home, icons) = (home.clone(), &mut self.browser.icons);
        if icons.len() >= MOST {
            icons.clear();
        }
        icons.insert((home, site), picture);
    }

    /// The icon of a page of the browser, by its id.
    pub fn icon_of_page(&self, id: &str) -> Option<&Pixels> {
        let page = self.browser.tabs.iter().find(|it| it.id == id)?;
        self.page_icon(&page.url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_its_scheme_and_its_place() {
        assert_eq!(site("http://localhost:5173/settings?a=b").as_deref(), Some("http://localhost:5173"));
        assert_eq!(site("about:blank"), None);
    }
}
