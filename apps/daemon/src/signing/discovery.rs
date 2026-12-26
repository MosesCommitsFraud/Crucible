//! What an MCP server says about its sign-in (RFC 9728), and what the server says that does it (RFC 8414).

use std::time::Duration;

use crucible_forge::web::{Asked, send_for};
use serde_json::Value;

const PATIENCE: Duration = Duration::from_secs(15);
/// What is said about a sign-in is short.
const MOST: usize = 256 * 1024;

pub use crucible_forge::web::origin;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub issuer: String,
    /// Where the user says yes.
    pub page: String,
    pub tokens: String,
    /// Where Crucible can introduce itself.
    pub registers: Option<String>,
    pub scopes: Vec<String>,
    pub basic: bool,
}

pub struct Said {
    pub status: u16,
    pub body: Value,
    pub challenge: Option<String>,
}

/// Nothing if nobody answered.
pub async fn ask(method: &str, url: &str, headers: &[String], body: Option<&str>) -> Option<Said> {
    let mut all = vec!["Accept: application/json".to_owned()];
    all.extend(headers.iter().cloned());
    let asked = Asked { method, url, headers: &all, body };
    let answer = send_for(asked, PATIENCE).await.ok()?;
    let body = if answer.text.len() > MOST {
        Value::Null
    } else {
        serde_json::from_str(&answer.text).unwrap_or_default()
    };
    Some(Said { status: answer.status, body, challenge: answer.challenge })
}

/// Whether anybody answers there. A server may hold the line for long, which is an answer too.
pub async fn asking(url: &str) -> Option<Said> {
    ask("HEAD", url, &[], None).await
}

/// Where something secret may go: with HTTPS anywhere, without it only to this computer.
fn safe(url: &str) -> Option<&str> {
    let start = origin(url)?;
    let host = start.split_once("://")?.1;
    if host.is_empty() || host.contains('@') || !url.bytes().all(|it| it.is_ascii_graphic()) {
        return None;
    }
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next()?,
        None => host.split(':').next()?,
    };
    let numbers: Option<std::net::Ipv4Addr> = name.parse().ok();
    let here = name == "localhost" || name == "::1" || numbers.is_some_and(|it| it.is_loopback());
    (url.starts_with("https://") || url.starts_with("http://") && here).then_some(url)
}

/// The same name, whether or not it ends in a slash.
pub fn same(one: &str, other: &str) -> bool {
    one.strip_suffix('/').unwrap_or(one) == other.strip_suffix('/').unwrap_or(other)
}

/// Whether `url` lies at that place or below it. A server may speak for all that it has.
fn holds(place: &str, url: &str) -> bool {
    let (Some((server, path)), Some((own, below))) = (halves(place), halves(url)) else { return false };
    server == own && below.strip_prefix(path).is_some_and(|it| it.is_empty() || it.starts_with('/'))
}

async fn about(url: String) -> Option<Value> {
    let said = ask("GET", &url, &[], None).await?;
    (said.status == 200 && said.body.is_object()).then_some(said.body)
}

/// The server and what comes behind it, without a slash at the end.
fn halves(url: &str) -> Option<(&str, &str)> {
    let server = origin(url)?;
    let path = url[server.len()..].split(['?', '#']).next().unwrap_or_default();
    Some((server, path.strip_suffix('/').unwrap_or(path)))
}

/// Some servers only say it to someone who asks without a sign-in. Another server than itself is not believed.
async fn challenged(url: &str) -> Option<Value> {
    let said = ask("GET", url, &[], None).await?;
    let challenge = said.challenge.filter(|_| said.status == 401)?;
    let place = challenge.split_once("resource_metadata=\"")?.1.split('"').next()?;
    let place = safe(place).filter(|it| origin(it) == origin(url))?;
    about(place.to_owned()).await
}

pub async fn discover(url: &str) -> Option<Found> {
    let (server, path) = halves(safe(url)?)?;
    let place = format!("{server}/.well-known/oauth-protected-resource");
    let mut resource = about(format!("{place}{path}")).await;
    if resource.is_none() && !path.is_empty() {
        resource = about(place).await;
    }
    if resource.is_none() {
        resource = challenged(url).await;
    }
    let resource = resource.unwrap_or_default();
    // It speaks of another server.
    if resource["resource"].as_str().is_some_and(|it| !holds(it, url)) {
        return None;
    }
    let issuer = safe(resource["authorization_servers"][0].as_str().unwrap_or(server))?;
    let (server, path) = halves(issuer)?;
    let places = [
        format!("{server}/.well-known/oauth-authorization-server{path}"),
        format!("{server}/.well-known/openid-configuration{path}"),
        format!("{server}{path}/.well-known/openid-configuration"),
    ];
    for place in places.into_iter().take(if path.is_empty() { 2 } else { 3 }) {
        if let Some(said) = about(place).await {
            return read(issuer, &resource, &said);
        }
    }
    None
}

fn read(issuer: &str, resource: &Value, said: &Value) -> Option<Found> {
    // Otherwise one server could send the sign-in for another one anywhere.
    said["issuer"].as_str().filter(|it| same(it, issuer))?;
    let place = |name: &str| said[name].as_str().and_then(safe).map(str::to_owned);
    let list = |it: &Value| -> Vec<String> {
        it.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let ways = list(&said["token_endpoint_auth_methods_supported"]);
    let takes = |way: &str| ways.iter().any(|it| it == way);
    Some(Found {
        issuer: issuer.to_owned(),
        page: place("authorization_endpoint")?,
        tokens: place("token_endpoint")?,
        registers: place("registration_endpoint"),
        scopes: list(&resource["scopes_supported"]),
        basic: ways.is_empty() || takes("client_secret_basic") && !takes("client_secret_post"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_speaks_for_all_below_it() {
        let url = "https://mcp.example.com/a/mcp";
        for good in ["https://mcp.example.com", "https://mcp.example.com/", "https://mcp.example.com/a", url]
        {
            assert!(holds(good, url), "{good}");
        }
        for bad in [
            "https://example.com",
            "https://mcp.example.com.evil.org",
            "http://mcp.example.com",
            "https://mcp.example.com/a/m",
            "https://mcp.example.com/a/mcp/x",
            "",
        ] {
            assert!(!holds(bad, url), "{bad}");
        }
    }

    #[test]
    fn nothing_secret_goes_out_in_the_open() {
        for good in
            ["https://mcp.example.com/a", "http://127.0.0.1:80/a", "http://localhost", "http://[::1]:3/a"]
        {
            assert_eq!(safe(good), Some(good));
        }
        let bad = [
            "http://example.com",
            "https://me:pw@example.com/",
            "ftp://example.com",
            "",
            "https://a b",
            "http://localhost.example.com",
        ];
        for bad in bad {
            assert_eq!(safe(bad), None, "{bad}");
        }
    }
}
