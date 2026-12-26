//! Local models on this computer: Ollama and llama-server, and the graphics cards they share with others.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::{Gpu, GpuConsumer, Local, LocalModel, ModelAct, Ollama, Pulling};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

/// A program that takes longer to answer is of no use here.
const PATIENCE: Duration = Duration::from_secs(5);
/// Loading a large model from a slow disk takes its time.
const LOADING: Duration = Duration::from_secs(300);
/// A large model over a slow line takes hours.
const PULLING: Duration = Duration::from_secs(6 * 60 * 60);

/// Loads, unloads or deletes a model of Ollama. Says why not, in Ollama's words where it has some.
pub async fn act(model: &str, act: ModelAct) -> Result<(), String> {
    if !named(model) {
        return Err(format!("{model:?} is no name of a model"));
    }
    match act {
        // An empty request loads it, and it stays for as long as asked.
        ModelAct::Load => {
            let body = serde_json::json!({ "model": model, "keep_alive": "10m" }).to_string();
            post(&address(std::env::var("OLLAMA_HOST").ok().as_deref()), "/api/generate", &body).await
        }
        ModelAct::Unload => done(run("ollama", &["stop", model]).await),
        ModelAct::Delete => done(run("ollama", &["rm", model]).await),
        ModelAct::Pull => pull(model, &address(std::env::var("OLLAMA_HOST").ok().as_deref())).await,
    }
}

fn done(ran: Option<Result<String, String>>) -> Result<(), String> {
    match ran {
        Some(Ok(_)) => Ok(()),
        Some(Err(said)) => Err(said),
        None => Err("ollama did not answer".into()),
    }
}

/// Such as `qwen2.5-coder:7b` or `library/llama3`.
fn named(model: &str) -> bool {
    !model.is_empty()
        && !model.starts_with('-')
        && model.chars().all(|it| it.is_ascii_alphanumeric() || ":._-/".contains(it))
}

/// Where Ollama's server listens, by `OLLAMA_HOST` as Ollama reads it, always on this computer.
fn address(host: Option<&str>) -> String {
    let host = host.map(str::trim).filter(|it| !it.is_empty()).unwrap_or("127.0.0.1:11434");
    let host = host.trim_start_matches("http://").trim_end_matches('/');
    let (name, port) = host.rsplit_once(':').unwrap_or((host, "11434"));
    let name = if name.is_empty() || name == "0.0.0.0" { "127.0.0.1" } else { name };
    format!("{name}:{port}")
}

/// A small HTTP request, enough for Ollama's server on this computer.
async fn post(address: &str, path: &str, body: &str) -> Result<(), String> {
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let exchange = async {
        let mut stream = tokio::net::TcpStream::connect(address).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = match tokio::time::timeout(LOADING, exchange).await {
        Ok(Ok(answer)) => String::from_utf8_lossy(&answer).into_owned(),
        Ok(Err(error)) => return Err(format!("Ollama's server at {address} is not reached: {error}")),
        Err(_) => return Err("Ollama took too long".into()),
    };
    let status = answer.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) == Some("200") {
        Ok(())
    } else {
        let said = answer.split("\r\n\r\n").nth(1).unwrap_or(status).trim();
        Err(said.to_owned())
    }
}

/// The download that runs now.
static PULLED: std::sync::Mutex<Option<Pulling>> = std::sync::Mutex::new(None);

/// Another download may begin, however this one ended.
struct Over;

impl Drop for Over {
    fn drop(&mut self) {
        if let Ok(mut pulled) = PULLED.lock() {
            *pulled = None;
        }
    }
}

/// Downloads over Ollama's server, which says how far it is a line at a time.
async fn pull(model: &str, address: &str) -> Result<(), String> {
    {
        let mut pulled = PULLED.lock().map_err(|_| "the download is out of reach".to_owned())?;
        if let Some(it) = pulled.as_ref() {
            return Err(format!("Ollama downloads {} already", it.model));
        }
        *pulled = Some(Pulling { model: model.to_owned(), status: "starting".into(), ..Pulling::default() });
    }
    let _over = Over;
    let body = serde_json::json!({ "model": model, "stream": true }).to_string();
    let request = format!(
        "POST /api/pull HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let exchange = async {
        let mut stream = tokio::net::TcpStream::connect(address)
            .await
            .map_err(|error| format!("Ollama's server at {address} is not reached: {error}"))?;
        stream.write_all(request.as_bytes()).await.map_err(|error| error.to_string())?;
        let mut lines = tokio::io::BufReader::new(stream).lines();
        let (mut failed, mut last) = (None, String::new());
        let mut status = String::new();
        while let Some(line) = lines.next_line().await.map_err(|error| error.to_string())? {
            if status.is_empty() {
                status = line.clone();
            }
            // The rest is the framing of HTTP.
            let Some(said) = line.trim().strip_prefix('{').map(|_| line.trim()) else { continue };
            match step(said) {
                Some(Step::Failed(said)) => failed = Some(said),
                Some(Step::Going(going)) => {
                    last.clone_from(&going.status);
                    if let Ok(mut pulled) = PULLED.lock() {
                        *pulled = Some(Pulling { model: model.to_owned(), ..going });
                    }
                }
                None => {}
            }
        }
        match failed {
            Some(said) => Err(said),
            None if status.split_whitespace().nth(1) != Some("200") => Err(status),
            // The status comes first, so only the last line says whether the model is there.
            None if last != "success" => Err("Ollama ended the download before it was done".into()),
            None => Ok(()),
        }
    };
    match tokio::time::timeout(PULLING, exchange).await {
        Ok(done) => done,
        Err(_) => Err("the download took longer than six hours".into()),
    }
}

enum Step {
    Going(Pulling),
    Failed(String),
}

/// A line such as `{"status":"pulling 6a0746a1ec1a","digest":"sha256:…","total":4683073184,"completed":241173}`.
fn step(line: &str) -> Option<Step> {
    let said: serde_json::Value = serde_json::from_str(line).ok()?;
    if let Some(error) = said.get("error").and_then(serde_json::Value::as_str) {
        return Some(Step::Failed(error.to_owned()));
    }
    let number = |key: &str| said.get(key).and_then(serde_json::Value::as_u64).unwrap_or_default();
    let status = said.get("status").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    Some(Step::Going(Pulling {
        model: String::new(),
        status,
        completed: number("completed"),
        total: number("total"),
    }))
}

/// Unloads every model Ollama holds, so that the graphics card is free for another program.
pub async fn unload_all() -> Result<(), String> {
    let Some(Ok(running)) = run("ollama", &["ps"]).await else { return Ok(()) };
    for row in table(&running) {
        if let Some(name) = row.first().filter(|it| named(it)) {
            done(run("ollama", &["stop", name]).await)?;
        }
    }
    Ok(())
}

pub async fn all() -> Local {
    let (gpus, consumers, ollama, llama_server) = tokio::join!(gpus(), consumers(), ollama(), llama_server());
    let pulling = PULLED.lock().ok().and_then(|it| it.clone()).map(Box::new);
    Local {
        gpus,
        consumers,
        ollama,
        llama_server,
        llama_running: crate::llama::running().map(Box::new),
        pulling,
    }
}

/// What the program wrote, if it ran and said it went well, and else what it wrote as its error.
async fn run(program: &str, arguments: &[&str]) -> Option<Result<String, String>> {
    run_for(program, arguments, PATIENCE).await
}

async fn run_for(program: &str, arguments: &[&str], patience: Duration) -> Option<Result<String, String>> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(patience, command.output()).await.ok()?.ok()?;
    let said = |it: &[u8]| String::from_utf8_lossy(it).trim().to_owned();
    Some(match output.status.success() {
        // Some have nothing to say but there, such as llama-server its version.
        true if output.stdout.trim_ascii().is_empty() => Ok(said(&output.stderr)),
        true => Ok(said(&output.stdout)),
        false => Err(said(&output.stderr)),
    })
}

async fn gpus() -> Vec<Gpu> {
    let query = "--query-gpu=name,memory.used,memory.total,utilization.gpu";
    match run("nvidia-smi", &[query, "--format=csv,noheader,nounits"]).await {
        Some(Ok(said)) => said.lines().filter_map(gpu).collect(),
        _ => Vec::new(),
    }
}

async fn consumers() -> Vec<GpuConsumer> {
    let query = "--query-compute-apps=pid,process_name,used_memory";
    match run("nvidia-smi", &[query, "--format=csv,noheader,nounits"]).await {
        Some(Ok(said)) => said.lines().filter_map(consumer).collect(),
        _ => Vec::new(),
    }
}

async fn ollama() -> Option<Ollama> {
    let version = run("ollama", &["--version"]).await?;
    // Without its server it says so, and still its own version.
    let version = match version {
        Ok(said) | Err(said) => {
            said.split_whitespace().find(|it| it.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned)
        }
    };
    let listed = run("ollama", &["list"]).await;
    let running = run("ollama", &["ps"]).await;
    let models = match listed {
        Some(Ok(said)) => {
            let loaded = match running {
                Some(Ok(running)) => table(&running),
                _ => Vec::new(),
            };
            Ok(models(&said, &loaded))
        }
        Some(Err(said)) => Err(said),
        None => Err("ollama did not answer".into()),
    };
    Some(Ollama { version, models })
}

async fn llama_server() -> Option<String> {
    let said = run("llama-server", &["--version"]).await?;
    // It writes its version as an error, and ends well anyway.
    let (Ok(said) | Err(said)) = said;
    let line = said.lines().find(|it| it.starts_with("version"))?;
    line.split_whitespace().nth(1).map(str::to_owned)
}

/// A line such as `NVIDIA GeForce RTX 4090, 1234, 24564, 5`.
fn gpu(line: &str) -> Option<Gpu> {
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    let [name, used, total, busy] = fields.as_slice() else { return None };
    Some(Gpu {
        name: (*name).to_owned(),
        used: used.parse().ok()?,
        total: total.parse().ok()?,
        busy: busy.parse().ok(),
    })
}

/// A line such as `4242, C:\\llama\\llama-server.exe, 9000`. Windows often says `[N/A]` for the memory.
fn consumer(line: &str) -> Option<GpuConsumer> {
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    let [pid, name, used] = fields.as_slice() else { return None };
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    Some(GpuConsumer { pid: pid.parse().ok()?, name: name.to_owned(), used: used.parse().ok() })
}

/// The rows of a table that Ollama prints, by its columns, which two spaces or more part. The header goes.
fn table(said: &str) -> Vec<Vec<String>> {
    let rows = said.lines().skip(1).filter(|it| !it.trim().is_empty());
    rows.map(|row| row.split("  ").map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned).collect())
        .collect()
}

/// The models of `ollama list`, with where `ollama ps` says the loaded ones run.
fn models(listed: &str, loaded: &[Vec<String>]) -> Vec<LocalModel> {
    let rows = table(listed);
    rows.into_iter()
        .filter_map(|row| {
            let name = row.first()?.clone();
            let size = row.get(2).cloned().unwrap_or_default();
            let running = loaded.iter().find(|it| it.first() == Some(&name));
            let loaded = running.and_then(|it| it.get(3)).cloned();
            Some(LocalModel { name, size, loaded })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_download_says_how_far_it_is() {
        let line = r#"{"status":"pulling 6a0746a1ec1a","digest":"sha256:6a07","total":4683073184,"completed":241173}"#;
        let Some(Step::Going(going)) = step(line) else { panic!() };
        assert_eq!(
            (going.status.as_str(), going.completed, going.total),
            ("pulling 6a0746a1ec1a", 241_173, 4_683_073_184)
        );
        let Some(Step::Failed(said)) = step(r#"{"error":"pull model manifest: file does not exist"}"#) else {
            panic!()
        };
        assert!(said.contains("does not exist"));
        assert!(step("1f4").is_none());
    }

    #[tokio::test]
    async fn a_download_that_is_cut_off_did_not_work_and_lets_others_begin() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap().to_string();
        let answers = async {
            // The first one never gets an answer, and whoever asked goes away.
            let _open = server.accept().await.unwrap();
            for last in ["pulling 6a07", "success"] {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut asked = [0; 1024];
                let _ = stream.read(&mut asked).await.unwrap();
                let said = format!(
                    "HTTP/1.1 200 OK\r\n\r\n{{\"status\":\"starting\"}}\n{{\"status\":\"{last}\"}}\n"
                );
                stream.write_all(said.as_bytes()).await.unwrap();
            }
        };
        let asks = async {
            let left = tokio::time::timeout(Duration::from_millis(200), pull("a", &address)).await;
            assert!(left.is_err());
            assert!(pull("b", &address).await.unwrap_err().contains("before it was done"));
            pull("c", &address).await.unwrap();
        };
        tokio::join!(answers, asks);
    }

    #[test]
    fn only_names_of_models_go_to_ollama() {
        assert!(named("qwen2.5-coder:7b") && named("library/llama3:latest"));
        assert!(!named("") && !named("--help") && !named("a b") && !named("x;y"));
    }

    #[test]
    fn ollamas_address_is_on_this_computer() {
        assert_eq!(address(None), "127.0.0.1:11434");
        assert_eq!(address(Some("0.0.0.0:9000")), "127.0.0.1:9000");
        assert_eq!(address(Some("http://localhost:11500/")), "localhost:11500");
        assert_eq!(address(Some("box")), "box:11434");
    }

    #[tokio::test]
    async fn a_model_is_loaded_with_an_empty_request() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap().to_string();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut asked = vec![0; 4096];
            let read = stream.read(&mut asked).await.unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").await.unwrap();
            String::from_utf8_lossy(&asked[..read]).into_owned()
        });
        post(&at, "/api/generate", r#"{"model":"m"}"#).await.unwrap();
        let asked = server.await.unwrap();
        assert!(
            asked.starts_with("POST /api/generate HTTP/1.1") && asked.ends_with(r#"{"model":"m"}"#),
            "{asked}"
        );
        let refused = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = refused.local_addr().unwrap().to_string();
        let server = tokio::spawn(async move {
            let (mut stream, _) = refused.accept().await.unwrap();
            let mut asked = vec![0; 4096];
            let _ = stream.read(&mut asked).await.unwrap();
            stream.write_all(b"HTTP/1.1 404 Not Found\r\n\r\n{\"error\":\"model not found\"}").await.unwrap();
        });
        let error = post(&at, "/api/generate", "{}").await.unwrap_err();
        server.await.unwrap();
        assert!(error.contains("model not found"), "{error}");
    }

    #[test]
    fn graphics_cards_and_their_consumers_are_read() {
        let card = gpu("NVIDIA GeForce RTX 4090, 1234, 24564, 5").unwrap();
        assert_eq!(
            (card.name.as_str(), card.used, card.total, card.busy),
            ("NVIDIA GeForce RTX 4090", 1234, 24564, Some(5))
        );
        assert_eq!(gpu("[N/A]").map(|it| it.name), None);
        let one = consumer("4242, C:\\llama\\llama-server.exe, 9000").unwrap();
        assert_eq!((one.pid, one.name.as_str(), one.used), (4242, "llama-server.exe", Some(9000)));
        assert_eq!(consumer("17, /usr/bin/python3, [N/A]").unwrap().used, None);
    }

    #[test]
    fn the_models_of_ollama_say_which_are_loaded() {
        let listed = "NAME               ID              SIZE      MODIFIED\n\
                      llama3.2:latest    a80c4f17acd5    2.0 GB    3 weeks ago\n\
                      qwen2.5-coder:7b   2b0496514337    4.7 GB    2 days ago\n";
        let running = "NAME               ID              SIZE      PROCESSOR    CONTEXT    UNTIL\n\
                       qwen2.5-coder:7b   2b0496514337    6.0 GB    100% GPU     4096       4 minutes from now\n";
        let found = models(listed, &table(running));
        let seen: Vec<_> =
            found.iter().map(|it| (it.name.as_str(), it.size.as_str(), it.loaded.as_deref())).collect();
        assert_eq!(
            seen,
            [("llama3.2:latest", "2.0 GB", None), ("qwen2.5-coder:7b", "4.7 GB", Some("100% GPU"))]
        );
    }
}
