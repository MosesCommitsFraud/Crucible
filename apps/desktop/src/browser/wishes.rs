//! What the user set about the browser: where links open, what the address bar searches and how a new tab looks. After
//! DevBench, see THIRD_PARTY_NOTICES.md.

use rune::TextEdit;
use rune_kit::MenuState;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::View;
use super::size::{Side, Size};
use crate::app::App;

/// Longer addresses of a search are none.
const LONGEST: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wishes {
    /// Links of the chat and of terminals open beside the chat instead of in the system's browser.
    pub links_inside: bool,
    pub engine: Engine,
    #[serde(skip_serializing_if = "Search::is_empty")]
    pub search: Search,
    /// A page an agent opens, or that the panel closes over, is shown above the chat.
    pub floats: bool,
    /// What a new tab begins with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    pub zoom: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<bool>,
}

impl Default for Wishes {
    fn default() -> Self {
        Self {
            links_inside: false,
            floats: true,
            engine: Engine::default(),
            search: Search::default(),
            size: None,
            zoom: 100,
            dark: None,
        }
    }
}

impl Wishes {
    pub fn view(self) -> View {
        let zoom = if super::ZOOMS.contains(&self.zoom) { self.zoom } else { 100 };
        View { zoom, size: self.size, dark: self.dark }
    }

    /// Where words go that are no address, with `%s` in their place.
    pub fn searches(self) -> &'static str {
        match self.engine {
            Engine::Own if self.search.works() => self.search.0,
            Engine::Own => Engine::DuckDuckGo.address(),
            engine => engine.address(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
    Brave,
    Kagi,
    Ecosia,
    /// The address the user wrote.
    Own,
}

impl Engine {
    pub const ALL: [Self; 7] =
        [Self::DuckDuckGo, Self::Google, Self::Bing, Self::Brave, Self::Kagi, Self::Ecosia, Self::Own];

    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::Brave => "Brave Search",
            Self::Kagi => "Kagi",
            Self::Ecosia => "Ecosia",
            Self::Own => return None,
        })
    }

    fn address(self) -> &'static str {
        match self {
            Self::DuckDuckGo | Self::Own => "https://duckduckgo.com/?q=%s",
            Self::Google => "https://www.google.com/search?q=%s",
            Self::Bing => "https://www.bing.com/search?q=%s",
            Self::Brave => "https://search.brave.com/search?q=%s",
            Self::Kagi => "https://kagi.com/search?q=%s",
            Self::Ecosia => "https://www.ecosia.org/search?q=%s",
        }
    }
}

/// The address of a search the user wrote. It lives as long as the program, so that the settings stay small to copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search(pub &'static str);

impl Search {
    pub fn new(written: &str) -> Self {
        Self(if written.is_empty() { "" } else { Box::leak(written.to_owned().into_boxed_str()) })
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether it searches: on one host, whatever is searched for.
    pub fn works(self) -> bool {
        let Some((scheme, rest)) = self.0.split_once("://") else { return false };
        let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
        let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
        web && self.0.len() <= LONGEST
            && !host.is_empty()
            && !host.contains("%s")
            && !self.0.contains(char::is_whitespace)
            && rest.contains("%s")
    }
}

impl Serialize for Search {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(to)
    }
}

impl<'de> Deserialize<'de> for Search {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Self::new(&String::deserialize(from)?))
    }
}

/// What is open or being written on the page of the settings.
#[derive(Default)]
pub struct Written {
    pub search: TextEdit,
    pub devices: MenuState,
    side: Option<(Side, TextEdit)>,
    pub profiles: crate::settings::ProfilesWritten,
    pub clearing: Vec<crate::settings::Clearing>,
}

impl App {
    /// The page of the settings opens.
    pub fn write_browser_wishes(&mut self) {
        self.browser_written = Written {
            search: TextEdit::new(self.settings.browsing.search.0),
            clearing: std::mem::take(&mut self.browser_written.clearing),
            ..Written::default()
        };
    }

    pub fn keep_search(&mut self) {
        let written = self.browser_written.search.text.trim();
        if written != self.settings.browsing.search.0 {
            self.settings.browsing.search = Search::new(written);
        }
    }

    /// The side of a new tab's size as it is written, or as it is.
    pub fn wished_side(&self, side: Side, size: Size) -> TextEdit {
        let written = self.browser_written.side.as_ref().filter(|it| it.0 == side);
        written.map_or_else(|| TextEdit::new(size.side(side).to_string()), |it| it.1.clone())
    }

    pub fn write_wished_side(&mut self, side: Side) -> &mut TextEdit {
        let points = self.settings.browsing.size.map_or(0, |it| it.side(side));
        let kept = self.browser_written.side.take().filter(|it| it.0 == side);
        &mut self
            .browser_written
            .side
            .insert(kept.unwrap_or_else(|| (side, TextEdit::new(points.to_string()))))
            .1
    }

    /// Takes the side that was written, if a page can be that long.
    pub fn take_wished_side(&mut self) {
        let Some((side, written)) = self.browser_written.side.take() else { return };
        let (Some(size), Ok(points)) = (self.settings.browsing.size, written.text.trim().parse()) else {
            return;
        };
        if points != size.side(side)
            && let Some(size) = size.with(side, points, false)
        {
            self.settings.browsing.size = Some(size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_of_ones_own_needs_a_host_and_a_place_for_the_words() {
        for it in ["https://a.example/?q=%s", "HTTP://a.example/%s", "https://a.example:8080/s/%s?x"] {
            assert!(Search(it).works(), "{it}");
        }
        for it in [
            "",
            "https://a.example/",
            "https://%s.example/",
            "https:///%s",
            "ftp://a/%s",
            "a/%s",
            "https://a b/%s",
        ] {
            assert!(!Search(it).works(), "{it}");
        }
        let own = |search| Wishes { engine: Engine::Own, search: Search(search), ..Wishes::default() };
        assert_eq!(own("https://a.example/?q=%s").searches(), "https://a.example/?q=%s");
        assert_eq!(own("nothing").searches(), Engine::DuckDuckGo.address());
    }

    #[test]
    fn it_reads_what_it_wrote_and_what_is_missing() {
        assert_eq!(serde_json::from_str::<Wishes>("{}").unwrap(), Wishes::default());
        let wishes = Wishes {
            links_inside: true,
            floats: false,
            engine: Engine::Own,
            search: Search("https://a.example/%s"),
            size: Size::of(3),
            zoom: 125,
            dark: Some(true),
        };
        let written = serde_json::to_string(&wishes).unwrap();
        assert_eq!(serde_json::from_str::<Wishes>(&written).unwrap(), wishes);
        assert_eq!(Wishes { zoom: 7, ..wishes }.view().zoom, 100);
    }
}
