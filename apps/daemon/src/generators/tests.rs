use crucible_agent::Prompt;
use crucible_agent::question::Purpose;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;

/// Answers each request with the next of `answers`, and gives what was asked.
async fn server(answers: Vec<(u16, Value)>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut asked = Vec::new();
        for (status, answer) in answers {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut said = Vec::new();
            loop {
                let mut part = [0; 4096];
                let length = stream.read(&mut part).await.unwrap();
                said.extend_from_slice(&part[..length]);
                let text = String::from_utf8_lossy(&said).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                let head = head.to_lowercase();
                let length = head.lines().find_map(|it| it.strip_prefix("content-length: "));
                if body.len() >= length.map_or(0, |it| it.parse().unwrap()) {
                    break;
                }
            }
            let answer = answer.to_string();
            let head =
                format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close", answer.len());
            stream.write_all(format!("{head}\r\n\r\n{answer}").as_bytes()).await.unwrap();
            asked.push(String::from_utf8(said).unwrap());
        }
        asked
    });
    (base, task)
}

fn generator(kind: GeneratorKind, url: String) -> Generator {
    Generator { id: "mine".into(), kind, url, key: "k3y".into(), ..Generator::default() }
}

fn ids(models: &[Model]) -> Vec<(&str, &str)> {
    models.iter().map(|it| (it.id.as_str(), it.name.as_str())).collect()
}

#[tokio::test]
async fn most_services_are_asked_as_openai_is() {
    let listed =
        json!({ "data": [{ "id": "small" }, { "id": "large", "name": "The large one" }, { "id": " " }] });
    let said = json!({ "choices": [{ "message": { "content": "Sure: {\"title\": \"A \\\"b\\\"\"}" } }] });
    let (url, task) = server(vec![(200, listed), (200, said)]).await;
    let mine = generator(GeneratorKind::OpenAi, url);
    assert_eq!(ids(&models(&mine).await.unwrap()), [("large", "The large one"), ("small", "small")]);
    let question = Question {
        purpose: Purpose::Title,
        prompt: Prompt { text: "Name it.\nNow.".into(), ..Prompt::default() },
        shape: json!({ "required": ["title"] }),
        folder: PathBuf::new(),
        model: "small".into(),
        effort: None,
    };
    let folder = tempfile::tempdir().unwrap();
    let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
    let answer = Writer(mine, secrets).question(question).unwrap().await.unwrap();
    assert_eq!(answer["title"], "A \"b\"");
    let asked = task.await.unwrap();
    assert!(asked[0].starts_with("GET /v1/models ") && asked[1].starts_with("POST /v1/chat/completions "));
    assert!(asked.iter().all(|it| it.contains("Authorization: Bearer k3y\r\n")));
    let body: Value = serde_json::from_str(asked[1].split_once("\r\n\r\n").unwrap().1).unwrap();
    let words = body["messages"][0]["content"].as_str().unwrap();
    assert!(body["model"] == "small" && words.starts_with("Name it.\nNow.") && words.contains("required"));
}

#[tokio::test]
async fn anthropic_gives_its_models_in_pages_and_wants_a_version() {
    let first = json!({ "data": [{ "id": "b", "display_name": "B" }], "has_more": true, "last_id": "b" });
    let second = json!({ "data": [{ "id": "a", "display_name": "A" }], "has_more": false, "last_id": "a" });
    let said = json!({ "content": [{ "type": "thinking" }, { "type": "text", "text": " OK " }] });
    let cut = json!({ "content": [{ "type": "text", "text": "O" }], "stop_reason": "max_tokens" });
    let (url, task) = server(vec![(200, first), (200, second), (200, said), (200, cut)]).await;
    let mine = generator(GeneratorKind::Anthropic, url);
    assert_eq!(ids(&models(&mine).await.unwrap()), [("a", "A"), ("b", "B")]);
    assert_eq!(write(&mine, "a", "Say OK.").await.unwrap(), "OK");
    assert!(write(&mine, "a", "Say OK.").await.is_err());
    let asked = task.await.unwrap();
    assert!(asked[1].starts_with("GET /v1/models?limit=1000&after_id=b "));
    assert!(asked.iter().all(|it| it.contains("x-api-key: k3y\r\n") && it.contains(VERSION)));
}

#[tokio::test]
async fn a_service_that_does_not_want_to_says_why() {
    let wrong = json!({ "error": { "message": "Incorrect API key." } });
    let (url, task) = server(vec![(401, wrong), (500, json!("broken")), (200, json!({}))]).await;
    let mine = Generator { name: "Mine".into(), ..generator(GeneratorKind::OpenAi, url) };
    let mut said = Vec::new();
    for _ in 0..3 {
        said.push(models(&mine).await.unwrap_err().to_string());
    }
    let expected = [
        "Mine rejected the API key: Incorrect API key.",
        "Mine answered with status 500",
        "Mine did not say its models",
    ];
    assert_eq!(said, expected);
    task.await.unwrap();
    assert!(models(&mine).await.unwrap_err().to_string().starts_with("could not reach Mine"));
}

#[test]
fn a_key_stays_here_and_goes_only_where_it_was_meant_for() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(FILE);
    let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
    let mut all = Generators { path: path.clone(), all: Vec::new(), secrets };
    let wanted = Generator {
        id: String::new(),
        ..generator(GeneratorKind::OpenAi, "https://api.openai.com/v1/".into())
    };
    let first = all.complete(wanted.clone(), |it| it == "openai").unwrap();
    assert_eq!((first.id.as_str(), first.url.as_str()), ("openai-2", "https://api.openai.com/v1"));
    all.change(Change::Keep(first)).unwrap();
    let shown = all.shown().remove(0);
    assert!(shown.key.is_empty() && shown.has_key);

    let again = all.complete(Generator { name: "Mine".into(), ..shown.clone() }, |_| false).unwrap();
    assert_eq!((again.key.as_str(), again.id.as_str()), ("k3y", "openai-2"));
    let elsewhere =
        all.complete(Generator { url: "http://localhost/v1".into(), ..shown }, |_| false).unwrap();
    assert!(elsewhere.key.is_empty());

    for url in ["", "api.openai.com", "https://", "https://a:b@c.org", "http://a?b", "http://a b"] {
        assert!(all.complete(Generator { url: url.into(), ..wanted.clone() }, |_| false).is_err(), "{url}");
    }
    assert!(all.complete(Generator { key: "a\nHost: b".into(), ..wanted }, |_| false).is_err());

    // Read from elsewhere, it is not kept here at all.
    let from = Some(crate::secrets::tests::at("key"));
    let read =
        all.complete(Generator { key_from: from.clone(), ..all.shown().remove(0) }, |_| false).unwrap();
    assert!(read.key.is_empty() && read.key_from == from);
    all.change(Change::Keep(read)).unwrap();
    assert!(all.shown()[0].has_key && !std::fs::read_to_string(&path).unwrap().contains("k3y"));
    all.forget_secrets("work").unwrap();
    assert!(!all.shown()[0].has_key);
    all.change(Change::Keep(again)).unwrap();

    all.change(Change::Switch("openai-2".into(), false)).unwrap();
    assert!(all.provider("openai-2").is_none() && all.accounts().all(|it| it.off()));
    let read: Vec<Generator> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((read.len(), read[0].key.as_str()), (1, "k3y"));
    all.change(Change::Forget("openai-2".into())).unwrap();
    assert!(all.shown().is_empty() && !std::fs::read_to_string(&path).unwrap().contains("k3y"));
}

#[tokio::test]
async fn a_key_from_elsewhere_is_read_when_it_is_needed() {
    let folder = tempfile::tempdir().unwrap();
    let (secrets, asked) = crate::secrets::tests::stand_in(folder.path());
    let of = |path| Generator {
        key: String::new(),
        key_from: Some(crate::secrets::tests::at(path)),
        ..generator(GeneratorKind::OpenAi, "http://localhost/v1".into())
    };
    assert_eq!(opened(&of("key"), &secrets).await.unwrap().key, "s3cret");
    assert_eq!(opened(&of("key"), &secrets).await.unwrap().key, "s3cret");
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_eq!(opened(&of("locked"), &secrets).await.unwrap_err().reason, Some(Reason::NoSecret));
}
