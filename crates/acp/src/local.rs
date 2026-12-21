//! The models of Ollama on this computer, offered to OpenCode as a provider of their own. OpenCode reaches
//! Ollama's server over its OpenAI-like interface; nothing is written to OpenCode's own settings.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Value, json};

/// The provider's name in OpenCode, apart from any `ollama` the user set up there.
pub const PROVIDER: &str = "crucible-ollama";
/// The same for llama-server, while Crucible runs it.
pub const LLAMA: &str = "crucible-llama";

/// Port and model file of the llama-server that runs now, as whoever runs it tells.
pub type Llama = fn() -> Option<(u16, String)>;
static LLAMA_SERVER: OnceLock<Llama> = OnceLock::new();

/// Says where to ask for the running llama-server; once.
pub fn llama_from(running: Llama) {
    let _ = LLAMA_SERVER.set(running);
}

/// The running llama-server's port and the name its model goes by.
pub fn llama() -> Option<(u16, String)> {
    let (port, file) = LLAMA_SERVER.get()?()?;
    Some((port, name(&file)))
}

/// What a model file is called in a list: its name without folder and ending.
fn name(file: &str) -> String {
    let path = Path::new(file);
    path.file_stem().map_or_else(|| file.to_owned(), |it| it.to_string_lossy().into_owned())
}
/// Ollama that does not answer this fast is not running.
const PATIENCE: Duration = Duration::from_millis(800);

/// Where Ollama's server listens, by `OLLAMA_HOST` as Ollama reads it, always on this computer.
fn address(host: Option<&str>) -> String {
    let host = host.map(str::trim).filter(|it| !it.is_empty()).unwrap_or("127.0.0.1:11434");
    let host = host.trim_start_matches("http://").trim_end_matches('/');
    let (name, port) = host.rsplit_once(':').unwrap_or((host, "11434"));
    let name = if name.is_empty() || name == "0.0.0.0" { "127.0.0.1" } else { name };
    format!("{name}:{port}")
}

/// The names of the models Ollama has, none if it does not run.
pub fn models() -> (String, Vec<String>) {
    let address = address(std::env::var("OLLAMA_HOST").ok().as_deref());
    let found = tags(&address).map(|it| names(&it)).unwrap_or_default();
    (address, found)
}

fn tags(address: &str) -> Option<String> {
    let at = address.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&at, PATIENCE).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let request = format!("GET /api/tags HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    (head.split_whitespace().nth(1) == Some("200")).then(|| body.to_owned())
}

/// From `{"models":[{"name":"qwen2.5-coder:7b",…}]}`, also when it came in chunks.
fn names(body: &str) -> Vec<String> {
    let start = body.find('{').unwrap_or(0);
    let end = body.rfind('}').map_or(body.len(), |it| it + 1);
    let Ok(said) = serde_json::from_str::<Value>(&body[start..end]) else { return Vec::new() };
    let listed = said["models"].as_array().cloned().unwrap_or_default();
    listed.iter().filter_map(|it| it["name"].as_str()).map(str::to_owned).collect()
}

/// The provider for OpenCode's settings, if there is a model.
pub fn provider(address: &str, models: &[String]) -> Option<Value> {
    if models.is_empty() {
        return None;
    }
    let models: serde_json::Map<String, Value> =
        models.iter().map(|it| (it.clone(), json!({ "name": format!("{it} (Ollama)") }))).collect();
    Some(json!({
        "npm": "@ai-sdk/openai-compatible",
        "name": "Ollama (Crucible)",
        "options": { "baseURL": format!("http://{address}/v1") },
        "models": models,
    }))
}

/// The provider for the running llama-server, which serves one model.
pub fn llama_provider(running: Option<(u16, String)>) -> Option<Value> {
    let (port, model) = running?;
    Some(json!({
        "npm": "@ai-sdk/openai-compatible",
        "name": "llama-server (Crucible)",
        "options": { "baseURL": format!("http://127.0.0.1:{port}/v1") },
        "models": { model.clone(): { "name": format!("{model} (llama-server)") } },
    }))
}

/// `environment` with the provider `id` in OpenCode's settings, beside what is there already.
pub fn add(environment: &mut Vec<(&'static str, String)>, id: &str, provider: Option<Value>) {
    const CONTENT: &str = "OPENCODE_CONFIG_CONTENT";
    let Some(provider) = provider else { return };
    let at = environment.iter().position(|(name, _)| *name == CONTENT);
    let mut config: Value =
        at.and_then(|at| serde_json::from_str(&environment[at].1).ok()).unwrap_or_else(|| json!({}));
    config["provider"][id] = provider;
    let config = config.to_string();
    match at {
        Some(at) => environment[at].1 = config,
        None => environment.push((CONTENT, config)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_are_read_from_ollamas_answer() {
        let body = r#"{"models":[{"name":"qwen2.5-coder:7b","size":4683073184},{"name":"llama3.2:latest"}]}"#;
        assert_eq!(names(body), ["qwen2.5-coder:7b", "llama3.2:latest"]);
        assert_eq!(names(&format!("7a\r\n{body}\r\n0\r\n")), ["qwen2.5-coder:7b", "llama3.2:latest"]);
        assert!(names("not json").is_empty());
    }

    #[test]
    fn ollama_is_asked_on_this_computer() {
        assert_eq!(address(None), "127.0.0.1:11434");
        assert_eq!(address(Some("0.0.0.0:9000")), "127.0.0.1:9000");
        assert_eq!(address(Some("http://localhost:11434/")), "localhost:11434");
    }

    #[test]
    fn the_provider_joins_what_opencode_is_given_already() {
        let provider = provider("127.0.0.1:11434", &["qwen2.5-coder:7b".into()]);
        assert_eq!(provider.as_ref().unwrap()["options"]["baseURL"], "http://127.0.0.1:11434/v1");
        let mut environment =
            vec![("OPENCODE_CONFIG_CONTENT", json!({ "agent": { "plan": {} } }).to_string())];
        add(&mut environment, PROVIDER, provider);
        let config: Value = serde_json::from_str(&environment[0].1).unwrap();
        assert!(config["agent"]["plan"].is_object());
        assert_eq!(
            config["provider"][PROVIDER]["models"]["qwen2.5-coder:7b"]["name"],
            "qwen2.5-coder:7b (Ollama)"
        );
        // Without a model, nothing changes.
        let mut none = Vec::new();
        add(&mut none, PROVIDER, super::provider("127.0.0.1:11434", &[]));
        assert!(none.is_empty());
    }

    #[test]
    fn a_running_llama_server_joins_ollama() {
        assert_eq!(name("/srv/models/qwen2.5-coder-7b-q4_k_m.gguf"), "qwen2.5-coder-7b-q4_k_m");
        let mut environment = Vec::new();
        add(&mut environment, PROVIDER, provider("127.0.0.1:11434", &["llama3.2:latest".into()]));
        add(&mut environment, LLAMA, llama_provider(Some((8081, "qwen".into()))));
        let config: Value = serde_json::from_str(&environment[0].1).unwrap();
        assert_eq!(config["provider"][LLAMA]["options"]["baseURL"], "http://127.0.0.1:8081/v1");
        assert_eq!(config["provider"][LLAMA]["models"]["qwen"]["name"], "qwen (llama-server)");
        assert!(config["provider"][PROVIDER]["models"]["llama3.2:latest"].is_object());
        assert!(llama_provider(None).is_none());
    }
}
