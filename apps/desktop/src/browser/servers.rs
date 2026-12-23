//! What listens on the computer of the thread, as an empty tab offers it. After DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Texts;

use super::visits::host;
use crate::app::App;

pub struct Server {
    pub port: u16,
    pub name: String,
    pub url: String,
}

/// Where the page of an action is, if this computer serves it: its port and its whole address.
fn local(page: &str) -> Option<(u16, String)> {
    let url = if page.contains("://") { page.to_owned() } else { format!("http://{page}") };
    let usual = match url.split_once("://")?.0.to_ascii_lowercase().as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let place = host(&url);
    let place = place.rsplit_once('@').map_or(place, |it| it.1);
    let (name, port) = match place.rsplit_once(':') {
        Some((name, port)) if !port.ends_with(']') => (name, port.parse().ok()?),
        _ => (place, usual),
    };
    let name = name.to_ascii_lowercase();
    let here = matches!(name.as_str(), "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]");
    (here || name.ends_with(".localhost")).then_some((port, url))
}

/// Those that an action of the project names come first, and open the page that stands there.
fn listed(ports: Vec<(u16, String)>, pages: &[(u16, String)]) -> Vec<Server> {
    let mut all: Vec<(bool, Server)> = ports
        .into_iter()
        .map(|(port, name)| {
            let page = pages.iter().find(|it| it.0 == port).map(|it| it.1.clone());
            let url = page.clone().unwrap_or_else(|| format!("http://localhost:{port}/"));
            (page.is_none(), Server { port, name, url })
        })
        .collect();
    all.sort_by_key(|(other, it)| (*other, it.port));
    all.into_iter().map(|it| it.1).collect()
}

pub fn servers(app: &App, texts: &Texts) -> Vec<Server> {
    let ports = app.servers.iter().flat_map(|it| it.ports.iter().map(move |port| (it, *port)));
    let ports = ports.map(|(it, port)| {
        (port, if it.name.is_empty() { texts.browser_listening.to_owned() } else { it.name.clone() })
    });
    let pages: Vec<_> = app.actions().iter().filter_map(|it| local(it.page.trim())).collect();
    listed(ports.collect(), &pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_opens_the_page_an_action_names() {
        assert_eq!(local("localhost:5173/admin?a=1"), Some((5173, "http://localhost:5173/admin?a=1".into())));
        assert_eq!(local("https://app.localhost/x").unwrap().0, 443);
        assert_eq!(local("http://[::1]:8080").unwrap().0, 8080);
        assert_eq!(local("http://[::1]/").unwrap().0, 80);
        for other in ["", "https://example.com:5173/", "ftp://localhost/", "localhost:none"] {
            assert!(local(other).is_none(), "{other}");
        }

        let pages = [local("localhost:9000/admin").unwrap(), local("localhost:1/gone").unwrap()];
        let all = listed([8080, 9000, 3000].map(|it| (it, "node".to_owned())).into(), &pages);
        let all: Vec<_> = all.iter().map(|it| it.url.as_str()).collect();
        assert_eq!(all, ["http://localhost:9000/admin", "http://localhost:3000/", "http://localhost:8080/"]);
    }
}
