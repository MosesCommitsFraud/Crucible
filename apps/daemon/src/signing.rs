//! Signing in to MCP servers with OAuth. Crucible does it once and keeps what it got to itself, and every agent gets
//! what the server wants to see. After T3 Code, see tools/licenses.toml.

mod discovery;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, McpClient, McpSetup, McpSign, Reason, ThreadId};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use discovery::{Found, Said, ask, asking, origin, same};

const FILE: &str = "mcp-sign-ins.json";
/// A sign-in that nobody finished by then is over.
const OPEN: Duration = Duration::from_secs(600);
/// What a server says about its sign-in is asked for again after this long.
const KNOWN: Duration = Duration::from_secs(600);
/// Whatever ends sooner than this is made new before it is used.
const MARGIN: u64 = 5 * 60_000;

/// What a server gave for a sign-in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Grant {
    token: String,
    /// What a new token is asked for with.
    #[serde(default)]
    again: Option<String>,
    /// In milliseconds since 1970.
    #[serde(default)]
    until: Option<u64>,
    /// Where new ones come from, and who vouches for that place.
    tokens: String,
    issuer: String,
    client: String,
    /// Only one that the server gave when Crucible introduced itself. The user's own stays with the server's settings.
    #[serde(default)]
    secret: Option<String>,
    /// The user set the client up by themselves.
    #[serde(default)]
    own: bool,
    /// The secret goes along as HTTP takes a name and a password.
    #[serde(default)]
    basic: bool,
}

impl Grant {
    fn ends_in(&self, margin: u64) -> bool {
        self.until.is_some_and(|it| it <= crate::engine::now() + margin)
    }
}

/// One that waits for the user to come back from the browser.
struct Attempt {
    begun: Instant,
    state: String,
    verifier: String,
    back: String,
    client: String,
    secret: Option<String>,
    own: bool,
    found: Found,
}

#[derive(Clone)]
pub struct SignIns(Arc<Inner>);

struct Inner {
    path: PathBuf,
    grants: Mutex<BTreeMap<String, Grant>>,
    attempts: Mutex<HashMap<String, Attempt>>,
    found: Mutex<HashMap<String, (Instant, Option<Found>)>>,
    /// One at a time for each server, since what makes a new token often works only once.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

fn held<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Two projects can call different servers the same.
fn key(server: &McpSetup) -> Option<String> {
    server.url.as_ref().map(|url| format!("{} {url}", server.name))
}

fn client(server: &McpSetup) -> Option<&McpClient> {
    server.client.as_ref().filter(|it| !it.id.is_empty())
}

fn secret(server: &McpSetup) -> Option<&str> {
    client(server).map(|it| it.secret.as_str()).filter(|it| !it.is_empty())
}

/// Whether a client of the user's own may be used there. What a server says about itself never decides alone where a
/// secret goes.
fn issuer_fits(server: &McpSetup, issuer: &str) -> bool {
    let Some(client) = client(server) else { return true };
    if !client.issuer.is_empty() {
        return same(&client.issuer, issuer);
    }
    secret(server).is_none() || server.url.as_deref().and_then(origin) == origin(issuer)
}

fn tokens_fit(server: &McpSetup, issuer: &str, tokens: &str) -> bool {
    match client(server) {
        Some(it) if !it.tokens.is_empty() => it.tokens == tokens,
        _ => secret(server).is_none() || origin(tokens) == origin(issuer),
    }
}

/// Whether what was given still is for the client that is set now.
fn fits(server: &McpSetup, own: bool, id: &str, issuer: &str, tokens: &str) -> bool {
    let named = client(server).map(|it| it.id.as_str());
    let named = if own { named == Some(id) } else { named.is_none() };
    named && tokens_fit(server, issuer, tokens) && issuer_fits(server, issuer)
}

fn random() -> String {
    let mut all = Sha256::new();
    // An id is random only in part.
    (0..8).for_each(|_| all.update(ThreadId::new().to_string()));
    URL_SAFE_NO_PAD.encode(all.finalize())
}

fn quoted(said: &str) -> String {
    let plain = |it: u8| it.is_ascii_alphanumeric() || b"-._~".contains(&it);
    said.bytes().map(|it| if plain(it) { char::from(it).to_string() } else { format!("%{it:02X}") }).collect()
}

fn form(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(name, it)| format!("{name}={}", quoted(it))).collect::<Vec<_>>().join("&")
}

/// The value of `name` behind the `?` of an address.
fn part(address: &str, name: &str) -> Option<String> {
    let query = address.split_once('?')?.1.split('#').next()?;
    let value = query.split('&').find_map(|it| it.split_once('=').filter(|it| it.0 == name))?.1;
    let mut bytes = Vec::new();
    let mut rest = value.bytes();
    while let Some(it) = rest.next() {
        bytes.push(match it {
            b'+' => b' ',
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            it => it,
        });
    }
    String::from_utf8(bytes).ok()
}

/// What a request for a token came to.
struct Given {
    token: String,
    again: Option<String>,
    until: Option<u64>,
}

struct Refused {
    why: Reason,
    /// What was given is worth nothing any more. Otherwise it may work again later.
    over: bool,
}

async fn give(
    tokens: &str,
    fields: &[(&str, &str)],
    (id, secret): (&str, Option<&str>),
    basic: bool,
) -> Result<Given, Refused> {
    let mut fields = fields.to_vec();
    fields.push(("client_id", id));
    let mut headers = vec!["Content-Type: application/x-www-form-urlencoded".to_owned()];
    match secret {
        Some(secret) if basic => {
            let both = STANDARD.encode(format!("{}:{}", quoted(id), quoted(secret)));
            headers.push(format!("Authorization: Basic {both}"));
        }
        Some(secret) => fields.push(("client_secret", secret)),
        None => {}
    }
    let refused = |why, over| Refused { why, over };
    let Some(Said { status, body, .. }) = ask("POST", tokens, &headers, Some(&form(&fields))).await else {
        return Err(refused(Reason::McpNoAnswer, false));
    };
    let text = |name: &str| body[name].as_str().map(str::to_owned);
    if let Some(token) = text("access_token").filter(|_| status == 200) {
        // It goes into a header.
        if token.is_empty() || !token.bytes().all(|it| it.is_ascii_graphic()) {
            return Err(refused(Reason::McpRefused, false));
        }
        let until = body["expires_in"]
            .as_u64()
            .map(|it| crate::engine::now().saturating_add(it.saturating_mul(1000)));
        return Ok(Given { token, again: text("refresh_token"), until });
    }
    Err(match text("error").as_deref() {
        // The client has to be put right, which does not cost what was given.
        Some("invalid_client" | "unauthorized_client") => refused(Reason::McpBadClient, false),
        Some("invalid_grant") => refused(Reason::McpRefused, matches!(status, 400 | 401)),
        _ => refused(Reason::McpRefused, false),
    })
}

/// Crucible introduces itself to the server, which makes it a client there.
async fn register(place: &str, back: &str) -> Result<(String, Option<String>), Failure> {
    let who = json!({
        "client_name": "Crucible",
        "redirect_uris": [back],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let headers = ["Content-Type: application/json".to_owned()];
    let said = ask("POST", place, &headers, Some(&who.to_string())).await;
    let said = said.ok_or(Failure::from(Reason::McpNoAnswer))?;
    let text = |name: &str| said.body[name].as_str().filter(|it| !it.is_empty()).map(str::to_owned);
    Ok((text("client_id").ok_or(Failure::from(Reason::McpNeedsClient))?, text("client_secret")))
}

impl SignIns {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let grants = path.exists().then(|| crate::private::read(&path).ok()).flatten();
        let grants = grants.and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self(Arc::new(Inner {
            path,
            grants: Mutex::new(grants),
            attempts: Mutex::default(),
            found: Mutex::default(),
            turns: Mutex::default(),
        }))
    }

    fn write(&self) -> Result<(), Failure> {
        let grants = held(&self.0.grants);
        let written = serde_json::to_vec_pretty(&*grants).map_err(|it| it.to_string());
        let written =
            written.and_then(|it| crate::private::write(&self.0.path, &it).map_err(|it| it.to_string()));
        written.map_err(|it| Failure::new(FailureKind::Internal, it))
    }

    async fn discover(&self, url: &str) -> Option<Found> {
        let known = held(&self.0.found).get(url).filter(|it| it.0.elapsed() < KNOWN).map(|it| it.1.clone());
        if let Some(known) = known {
            return known;
        }
        let found = discovery::discover(url).await;
        held(&self.0.found).insert(url.to_owned(), (Instant::now(), found.clone()));
        found
    }

    /// The page where the user says yes. It ends at an address of this computer where nobody listens: the user brings
    /// it here, since the browser may be on another computer than the daemon.
    pub async fn start(&self, server: &McpSetup) -> Result<String, Failure> {
        let (Some(key), Some(url)) = (key(server), &server.url) else {
            return Err(Reason::McpNoSignIn.into());
        };
        let found = self.discover(url).await.ok_or(Failure::from(Reason::McpNoSignIn))?;
        if !tokens_fit(server, &found.issuer, &found.tokens) || !issuer_fits(server, &found.issuer) {
            return Err(Reason::McpStrange.into());
        }
        let port = 20_000
            + Sha256::digest(random()).iter().fold(0_u32, |all, it| (all * 256 + u32::from(*it)) % 40_000);
        let back = format!("http://127.0.0.1:{port}/callback");
        let (id, secret) = match (client(server), &found.registers) {
            (Some(own), _) => (own.id.clone(), None),
            (None, Some(place)) => register(place, &back).await?,
            (None, None) => return Err(Reason::McpNeedsClient.into()),
        };
        let (state, verifier) = (random(), random());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let scopes = found.scopes.join(" ");
        let mut fields = vec![
            ("response_type", "code"),
            ("client_id", &id),
            ("redirect_uri", &back),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("resource", url),
        ];
        if !scopes.is_empty() {
            fields.push(("scope", &scopes));
        }
        // It only lets one stay signed in if it is asked for that.
        if origin(&found.page).is_some_and(|it| it.ends_with("google.com")) {
            fields.extend([("access_type", "offline"), ("prompt", "consent")]);
        }
        let page =
            format!("{}{}{}", found.page, if found.page.contains('?') { "&" } else { "?" }, form(&fields));
        let own = client(server).is_some();
        let attempt =
            Attempt { begun: Instant::now(), state, verifier, back, client: id, secret, own, found };
        held(&self.0.attempts).insert(key, attempt);
        Ok(page)
    }

    /// With the address the browser ended at.
    pub async fn finish(&self, server: &McpSetup, address: &str) -> Result<(), Failure> {
        let (Some(key), Some(url)) = (key(server), &server.url) else {
            return Err(Reason::McpNoSignIn.into());
        };
        let address = address.trim();
        // Browsers hide how it begins.
        let address = if address.contains("://") { address.to_owned() } else { format!("http://{address}") };
        let turn = self.turn(&key);
        let _turn = turn.lock().await;
        let (code, attempt) = {
            let mut attempts = held(&self.0.attempts);
            let good = attempts.get(&key).filter(|it| {
                it.begun.elapsed() < OPEN
                    && fits(server, it.own, &it.client, &it.found.issuer, &it.found.tokens)
            });
            let Some(attempt) = good else {
                attempts.remove(&key);
                return Err(Reason::McpAgain.into());
            };
            let place = address.split(['?', '#']).next().unwrap_or_default();
            if place != attempt.back || part(&address, "state").as_deref() != Some(&attempt.state) {
                return Err(Reason::McpOtherAddress.into());
            }
            let Some(code) = part(&address, "code") else {
                let declined = part(&address, "error").as_deref() == Some("access_denied");
                return Err(if declined { Reason::McpDeclined } else { Reason::McpAgain }.into());
            };
            // It works only once.
            let Some(attempt) = attempts.remove(&key) else { return Err(Reason::McpAgain.into()) };
            (code, attempt)
        };
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &attempt.back),
            ("code_verifier", &attempt.verifier),
            ("resource", url),
        ];
        let secret = attempt.secret.as_deref().or(secret(server).filter(|_| attempt.own));
        let Found { issuer, tokens, basic, .. } = attempt.found;
        let given = give(&tokens, &fields, (&attempt.client, secret), basic).await;
        let given = given.map_err(|it| Failure::from(it.why))?;
        let (client, secret, own) = (attempt.client, attempt.secret, attempt.own);
        let Given { token, again, until } = given;
        let grant = Grant { token, again, until, tokens, issuer, client, secret, own, basic };
        held(&self.0.grants).insert(key, grant);
        self.write()
    }

    fn turn(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        held(&self.0.turns).entry(key.to_owned()).or_default().clone()
    }

    fn grant(&self, server: &McpSetup, key: &str) -> Option<Grant> {
        let grant = held(&self.0.grants).get(key).cloned();
        grant.filter(|it| fits(server, it.own, &it.client, &it.issuer, &it.tokens))
    }

    /// One that works for a few minutes more, if the user is signed in there.
    pub async fn token(&self, server: &McpSetup) -> Option<String> {
        let (key, url) = (key(server)?, server.url.as_ref()?);
        self.grant(server, &key)?;
        let turn = self.turn(&key);
        let _turn = turn.lock().await;
        let grant = self.grant(server, &key)?;
        if !grant.ends_in(MARGIN) {
            return Some(grant.token);
        }
        let new = match &grant.again {
            None => None,
            Some(again) => {
                let fields = [("grant_type", "refresh_token"), ("refresh_token", again), ("resource", url)];
                let secret = grant.secret.as_deref().or(secret(server).filter(|_| grant.own));
                Some(give(&grant.tokens, &fields, (&grant.client, secret), grant.basic).await)
            }
        };
        // Signed out meanwhile.
        self.grant(server, &key)?;
        match new {
            Some(Ok(Given { token, again, until })) => {
                let again = again.or(grant.again);
                held(&self.0.grants).insert(key, Grant { token: token.clone(), again, until, ..grant });
                if let Err(failure) = self.write() {
                    log::warn!("the sign-in to {} could not be kept: {}", server.name, failure.message);
                }
                Some(token)
            }
            // It still works for the rest of its time.
            _ if !grant.ends_in(0) => Some(grant.token),
            Some(Err(Refused { over: false, .. })) => None,
            _ => {
                held(&self.0.grants).remove(&key);
                let _ = self.write();
                None
            }
        }
    }

    pub fn forget(&self, server: &McpSetup) -> Result<(), Failure> {
        let Some(key) = key(server) else { return Ok(()) };
        held(&self.0.attempts).remove(&key);
        if held(&self.0.grants).remove(&key).is_none() {
            return Ok(());
        }
        self.write()
    }

    /// How it stands with a server over HTTP.
    pub async fn state(&self, server: &McpSetup) -> Option<McpSign> {
        let url = server.url.as_ref()?;
        // Whoever has a token of their own needs nothing else.
        if has_token(server) {
            return Some(McpSign::Fine);
        }
        if self.token(server).await.is_some() {
            return Some(McpSign::In);
        }
        if self.discover(url).await.is_some() {
            return Some(McpSign::Out);
        }
        Some(if asking(url).await.is_some() { McpSign::Fine } else { McpSign::Unreachable })
    }

    /// The same servers, and what those the user is signed in to want to see goes along.
    pub fn fill(&self, mut servers: Vec<McpSetup>) -> Vec<McpSetup> {
        for server in &mut servers {
            if !has_token(server) {
                let grant = key(server).and_then(|key| self.grant(server, &key));
                server.token = grant.filter(|it| !it.ends_in(0)).map(|it| it.token);
            }
            // It is nobody else's business.
            server.client = None;
        }
        servers
    }

    /// Makes what ends soon new, so that sessions never wait for it.
    pub fn renew(&self, servers: &[McpSetup]) {
        for server in servers.iter().filter(|it| !it.off) {
            let grant = key(server).and_then(|key| self.grant(server, &key));
            if grant.is_some_and(|it| it.ends_in(MARGIN)) {
                let (signing, server) = (self.clone(), server.clone());
                tokio::spawn(async move { signing.token(&server).await });
            }
        }
    }

    /// Forgets the sign-ins of servers that are gone or have another address now.
    pub fn keep_only(&self, servers: &[McpSetup]) {
        let known: Vec<String> = servers.iter().filter_map(key).collect();
        let mut grants = held(&self.0.grants);
        let before = grants.len();
        grants.retain(|key, _| known.contains(key));
        let changed = grants.len() != before;
        drop(grants);
        if changed && let Err(failure) = self.write() {
            log::warn!("sign-ins of MCP servers that are gone could not be removed: {}", failure.message);
        }
    }

    /// What servers said about their sign-in counts no more.
    pub fn look_again(&self) {
        held(&self.0.found).clear();
    }
}

fn has_token(server: &McpSetup) -> bool {
    server.headers.iter().any(|it| it.0.eq_ignore_ascii_case("authorization"))
}

#[cfg(test)]
mod tests;
