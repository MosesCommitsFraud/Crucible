#![allow(clippy::unwrap_used)]

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;

/// What the stand-in was sent, and what it is to say to requests for a token.
#[derive(Default)]
struct Behind {
    seen: Vec<(String, String)>,
    tokens: Vec<(u16, Value)>,
    /// Whether it lets anybody introduce themselves.
    closed: bool,
}

type Shared = Arc<Mutex<Behind>>;

/// An MCP server that signs people in by itself. Nothing leaves this computer.
async fn stand_in() -> (McpSetup, Shared) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let behind = Shared::default();
    let (own, place) = (behind.clone(), base.clone());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut said = Vec::new();
            let (head, body) = loop {
                let mut part = [0; 4096];
                let length = stream.read(&mut part).await.unwrap_or_default();
                said.extend_from_slice(&part[..length]);
                let text = String::from_utf8_lossy(&said).into_owned();
                let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                let wanted = head.to_lowercase();
                let wanted =
                    wanted.lines().find_map(|it| it.strip_prefix("content-length: ").map(str::to_owned));
                if length == 0
                    || text.contains("\r\n\r\n") && body.len() >= wanted.map_or(0, |it| it.parse().unwrap())
                {
                    break (head.to_owned(), body.to_owned());
                }
            };
            let line = head.lines().next().unwrap_or_default().to_owned();
            let path = line.split(' ').nth(1).unwrap_or_default();
            let (status, answer) = {
                let mut behind = own.lock().unwrap();
                match path {
                    "/.well-known/oauth-protected-resource/mcp" => (
                        200,
                        json!({ "resource": format!("{place}/mcp"),
                        "authorization_servers": [format!("{place}/auth")], "scopes_supported": ["read", "write"] }),
                    ),
                    "/.well-known/oauth-authorization-server/auth" => {
                        let mut all = json!({ "issuer": format!("{place}/auth"),
                            "authorization_endpoint": format!("{place}/yes"), "token_endpoint": format!("{place}/token"),
                            "token_endpoint_auth_methods_supported": ["none", "client_secret_post"] });
                        if !behind.closed {
                            all["registration_endpoint"] = json!(format!("{place}/register"));
                        }
                        (200, all)
                    }
                    "/register" => (201, json!({ "client_id": "crucible-1" })),
                    "/token" if behind.tokens.is_empty() => (400, json!({ "error": "invalid_grant" })),
                    "/token" => behind.tokens.remove(0),
                    _ => (404, json!({})),
                }
            };
            own.lock().unwrap().seen.push((path.to_owned(), body));
            let answer = answer.to_string();
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answer.len()
            );
            let _ = stream.write_all(format!("{head}{answer}").as_bytes()).await;
        }
    });
    (McpSetup { name: "notes".into(), url: Some(format!("{base}/mcp")), ..McpSetup::default() }, behind)
}

/// The address the browser would end at.
fn back(page: &str, code: &str) -> String {
    format!("{}?code={code}&state={}", part(page, "redirect_uri").unwrap(), part(page, "state").unwrap())
}

fn token(name: &str, lasts: u64) -> (u16, Value) {
    (200, json!({ "access_token": name, "refresh_token": format!("{name}-again"), "expires_in": lasts }))
}

#[tokio::test]
async fn the_user_signs_in_once_and_stays_signed_in() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path());
    std::fs::create_dir_all(profile.data()).unwrap();
    let all = SignIns::open(&profile);
    let (server, behind) = stand_in().await;
    assert_eq!(all.state(&server).await, Some(McpSign::Out));
    let page = all.start(&server).await.unwrap();
    assert_eq!(part(&page, "client_id").as_deref(), Some("crucible-1"));
    assert_eq!(part(&page, "scope").as_deref(), Some("read write"));
    assert_eq!(part(&page, "resource"), server.url);

    // The address of something else, and of somebody who said no.
    let wrong = back(&page, "c0de").replace("state=", "state=x");
    assert_eq!(all.finish(&server, &wrong).await.unwrap_err().reason, Some(Reason::McpOtherAddress));
    let no = back(&page, "").replace("code=", "error=access_denied&none=");
    assert_eq!(all.finish(&server, &no).await.unwrap_err().reason, Some(Reason::McpDeclined));

    // The first one is over at once.
    behind.lock().unwrap().tokens = vec![token("t1", 60), token("t2", 3600)];
    let address = back(&page, "c0de");
    all.finish(&server, address.strip_prefix("http://").unwrap()).await.unwrap();
    let sent = behind.lock().unwrap().seen.last().unwrap().1.clone();
    let challenge = part(&page, "code_challenge").unwrap();
    let verifier = part(&format!("?{sent}"), "code_verifier").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)), challenge);
    assert!(sent.contains("code=c0de&") && sent.contains("client_id=crucible-1"));
    assert_eq!(all.finish(&server, &address).await.unwrap_err().reason, Some(Reason::McpAgain));

    assert_eq!(all.token(&server).await.as_deref(), Some("t2"));
    assert!(behind.lock().unwrap().seen.last().unwrap().1.contains("refresh_token=t1-again"));
    let again = SignIns::open(&profile);
    assert_eq!(again.state(&server).await, Some(McpSign::In));
    let sent = again.fill(vec![server.clone()]).remove(0).sent();
    assert_eq!(sent, [("Authorization".to_owned(), "Bearer t2".to_owned())]);
    // Another server of that name gets nothing.
    let other = McpSetup { url: Some("https://example.com/mcp".into()), ..server.clone() };
    assert_eq!(again.token(&other).await, None);
    again.keep_only(&[other]);
    assert_eq!(SignIns::open(&profile).token(&server).await, None);
    again.forget(&server).unwrap();
    assert_eq!(SignIns::open(&profile).token(&server).await, None);
}

#[tokio::test]
async fn a_sign_in_that_is_over_is_forgotten_and_one_that_may_work_again_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path());
    std::fs::create_dir_all(profile.data()).unwrap();
    let all = SignIns::open(&profile);
    let (server, behind) = stand_in().await;
    let page = all.start(&server).await.unwrap();
    behind.lock().unwrap().tokens =
        vec![token("t1", 0), (500, json!({})), token("t2", 0), (400, json!({ "error": "invalid_grant" }))];
    all.finish(&server, &back(&page, "c")).await.unwrap();
    assert_eq!(all.token(&server).await, None);
    assert_eq!(all.token(&server).await.as_deref(), Some("t2"));
    assert_eq!(all.token(&server).await, None);
    let asked = behind.lock().unwrap().seen.len();
    assert_eq!(all.token(&server).await, None);
    assert_eq!(behind.lock().unwrap().seen.len(), asked, "there is nothing left to ask with");
}

#[tokio::test]
async fn a_client_of_ones_own_keeps_its_secret_from_strangers() {
    let dir = tempfile::tempdir().unwrap();
    let all = SignIns::open(&Profile::new(dir.path()));
    let (server, behind) = stand_in().await;
    behind.lock().unwrap().closed = true;
    assert_eq!(all.start(&server).await.unwrap_err().reason, Some(Reason::McpNeedsClient));
    let own = |issuer: &str| {
        let client = McpClient {
            id: "mine".into(),
            secret: "s3cret".into(),
            issuer: issuer.into(),
            ..McpClient::default()
        };
        McpSetup { client: Some(client), ..server.clone() }
    };
    let page = all.start(&own("")).await.unwrap();
    assert_eq!(part(&page, "client_id").as_deref(), Some("mine"));
    assert!(!page.contains("s3cret"));
    let strange = all.start(&own("https://login.example.com")).await.unwrap_err();
    assert_eq!(strange.reason, Some(Reason::McpStrange));
    // Another client was set while the browser was open.
    let other = all.finish(&server, &back(&page, "c")).await.unwrap_err();
    assert_eq!(other.reason, Some(Reason::McpAgain));
    assert!(!behind.lock().unwrap().seen.iter().any(|it| it.0 == "/token"));
}
