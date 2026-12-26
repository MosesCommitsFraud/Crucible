//! Ports of other computers that programs on this one reach, each because the user asked for it. After T3 Code, see
//! tools/licenses.toml.

use std::collections::BTreeMap;
use std::sync::Arc;

use crucible_client::forward::{Forward, Refusal};
use crucible_client::ssh::Host;
use rune::Tx;

use crate::app::App;
use crate::environments::join::said_trouble;
use crate::others::Reach;
use crate::toasts::Tone;

pub struct Forwarded {
    /// The address of the computer it belongs to.
    pub of: Arc<str>,
    /// The port there, and the one here.
    pub far: u16,
    pub here: u16,
    /// It ends with this. Only a scene has none.
    _held: Option<Forward>,
}

/// What comes once a port is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    /// Says where it is now.
    Say,
    /// Shows this page of it in the user's own browser.
    Open(String),
}

#[derive(Default)]
pub struct Forwards {
    pub all: Vec<Forwarded>,
    opening: BTreeMap<(Arc<str>, u16), Then>,
    /// A page to show as soon as there is a window to do it.
    page: Option<String>,
}

impl Forwards {
    pub fn get(&self, of: &str, far: u16) -> Option<&Forwarded> {
        self.all.iter().find(|it| *it.of == *of && it.far == far)
    }

    pub fn is_opening(&self, of: &str, far: u16) -> bool {
        self.opening.keys().any(|it| *it.0 == *of && it.1 == far)
    }

    pub fn end(&mut self, of: &str, far: u16) {
        self.all.retain(|it| *it.of != *of || it.far != far);
        self.opening.retain(|it, _| *it.0 != *of || it.1 != far);
    }

    /// Everything of a computer that the user leaves.
    pub fn end_of(&mut self, of: &str) {
        self.all.retain(|it| *it.of != *of);
        self.opening.retain(|it, _| *it.0 != *of);
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&mut self, of: &Arc<str>, far: u16, here: u16) {
        self.all.push(Forwarded { of: of.clone(), far, here, _held: None });
    }
}

/// The parts of an address that leads to the computer it is opened on: its scheme, its name if it has one of its own,
/// its port and what comes after.
fn at_home(url: &str) -> Option<(&str, &str, u16, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let usual = match scheme {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let (place, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let bracketed = place.starts_with('[') && place.ends_with(']');
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) if !bracketed => (host, port.parse().ok()?),
        _ => (place, usual),
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let numbers = |it: &str| it.parse::<std::net::Ipv4Addr>();
    let own = host == "localhost"
        || host.ends_with(".localhost")
        || matches!(host.as_str(), "[::1]" | "[::]")
        || numbers(&host).is_ok_and(|it| it.is_loopback() || it.is_unspecified());
    // A server may tell its pages apart by the name before it, which leads to any computer itself.
    let name = if host.ends_with(".localhost") { &place[..host.len()] } else { "localhost" };
    own.then_some((scheme, name, port, path))
}

impl App {
    /// The other computer whose ports are meant in front of the user.
    pub fn ports_of(&self) -> Option<Arc<str>> {
        self.elsewhere().map(|it| it.address.clone())
    }

    /// Shows a page in the user's own browser. What leads to the computer of the open thread is reached from here
    /// first.
    pub fn open_outside(&mut self, url: &str, tx: &mut Tx) {
        match (self.ports_of(), at_home(url)) {
            (Some(of), Some((_, _, port, _))) => {
                self.forward(&of, port, Then::Open(url.to_owned()));
                self.show_forwarded(tx);
            }
            _ => drop(tx.open_url(url)),
        }
    }

    pub fn forward(&mut self, of: &Arc<str>, far: u16, then: Then) {
        if let Some(here) = self.forwards.get(of, far).map(|it| it.here) {
            return self.reached(far, here, then);
        }
        let connected = self.others.get(of).is_some_and(|it| it.reach == Reach::Connected);
        let Some(host) = Host::parse(of).filter(|_| connected) else {
            let texts = self.texts(self.language.as_deref());
            let why = texts.port_lost.replacen("{}", &far.to_string(), 1);
            return self.not_reached(far, why);
        };
        let waits = self.forwards.opening.insert((of.clone(), far), then).is_some();
        if let Some(link) = self.link.as_ref().filter(|_| !waits) {
            link.forward(of.clone(), host, far);
        }
    }

    /// It is there, or it will not be. Nobody waits for it any more if the user ended it meanwhile.
    pub fn forwarded(&mut self, of: Arc<str>, far: u16, result: Result<Forward, Refusal>) {
        let Some(then) = self.forwards.opening.remove(&(of.clone(), far)) else { return };
        let texts = self.texts(self.language.as_deref());
        let why = match (result, then) {
            (Ok(held), then) => {
                let here = held.port();
                self.forwards.all.push(Forwarded { of, far, here, _held: Some(held) });
                return self.reached(far, here, then);
            }
            // Nothing stands between.
            (Err(Refusal::Here), Then::Open(url)) => {
                self.forwards.page = Some(url);
                return;
            }
            (Err(Refusal::Here), _) => texts.port_here.replacen("{}", &far.to_string(), 1),
            (Err(Refusal::Forbidden), _) => texts.port_forbidden.to_owned(),
            (Err(Refusal::Trouble(trouble)), _) => said_trouble(&trouble, texts).to_owned(),
        };
        self.not_reached(far, why);
    }

    fn reached(&mut self, far: u16, here: u16, then: Then) {
        match then {
            Then::Nothing => {}
            Then::Say => {
                let texts = self.texts(self.language.as_deref());
                let title = texts.port_done.replacen("{}", &far.to_string(), 1);
                let about = texts.port_done_why.replacen("{}", &here.to_string(), 1);
                self.say(title, Some(about), Tone::Good);
            }
            Then::Open(url) => {
                self.forwards.page =
                    at_home(&url).map(|(scheme, name, _, path)| format!("{scheme}://{name}:{here}{path}"));
            }
        }
    }

    fn not_reached(&mut self, far: u16, why: String) {
        let texts = self.texts(self.language.as_deref());
        self.say(texts.port_failed.replacen("{}", &far.to_string(), 1), Some(why), Tone::Warning);
    }

    /// Opens the page that waited for its port.
    pub fn show_forwarded(&mut self, tx: &mut Tx) {
        if let Some(url) = self.forwards.page.take() {
            drop(tx.open_url(&url));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_another_computer_is_shown_once_its_port_is_reached() {
        let mut app = App::new();
        (crate::demo::SCENES.iter().find(|it| it.0 == "ports").unwrap().1)(&mut app);
        let of = app.ports_of().unwrap();
        // Something here had the port already.
        app.forwards.end(&of, 5173);
        app.forwards.pretend(&of, 5173, 50_123);
        app.forward(&of, 5173, Then::Open("http://127.0.0.1:5173/a?b".into()));
        assert_eq!(app.forwards.page.take().as_deref(), Some("http://localhost:50123/a?b"));
        // A server may tell its pages apart by the name.
        app.forward(&of, 5173, Then::Open("http://tenant.localhost:5173/x".into()));
        assert_eq!(app.forwards.page.take().as_deref(), Some("http://tenant.localhost:50123/x"));

        // The way may lead back to this computer. Then the address is right as it is.
        let url = "http://localhost:5432/";
        app.forward(&of, 5432, Then::Open(url.into()));
        assert!(app.forwards.is_opening(&of, 5432) && app.forwards.page.is_none());
        app.forwarded(of.clone(), 5432, Err(Refusal::Here));
        assert_eq!(app.forwards.page.take().as_deref(), Some(url));

        // What the user does not wait for any more says nothing.
        app.forward(&of, 5432, Then::Say);
        app.forwards.end(&of, 5432);
        app.forwarded(of.clone(), 5432, Err(Refusal::Forbidden));
        assert!(app.toasts.entries().is_empty());

        app.disconnect(&of);
        assert!(app.forwards.all.is_empty(), "nothing stays of a computer that is left");
    }

    #[test]
    fn addresses_of_the_computer_itself_are_known() {
        for (url, parts) in [
            ("http://localhost:5173/a?b#c", ("http", "localhost", 5173, "/a?b#c")),
            ("https://app.localhost", ("https", "app.localhost", 443, "")),
            ("http://127.0.0.1?a", ("http", "localhost", 80, "?a")),
            ("http://0.0.0.0:8080/", ("http", "localhost", 8080, "/")),
            ("http://[::1]:3000/x", ("http", "localhost", 3000, "/x")),
            ("http://[::1]/x", ("http", "localhost", 80, "/x")),
        ] {
            assert_eq!(at_home(url), Some(parts), "{url}");
        }
        for url in [
            "https://example.com/localhost:80",
            "http://localhost.example.com",
            "http://localhost@example.com/",
            "http://10.0.0.2:80/",
            "file:///tmp",
            "ws://localhost:1",
            "http://localhost:99999/",
        ] {
            assert_eq!(at_home(url), None, "{url}");
        }
    }
}
