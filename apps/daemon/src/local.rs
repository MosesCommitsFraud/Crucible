//! Local models on this computer: Ollama and llama-server, and the graphics cards they share with others.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::{Gpu, GpuConsumer, Local, LocalModel, Ollama};
use tokio::process::Command;

/// A program that takes longer to answer is of no use here.
const PATIENCE: Duration = Duration::from_secs(5);

pub async fn all() -> Local {
    let (gpus, consumers, ollama, llama_server) = tokio::join!(gpus(), consumers(), ollama(), llama_server());
    Local { gpus, consumers, ollama, llama_server }
}

/// What the program wrote, if it ran and said it went well, and else what it wrote as its error.
async fn run(program: &str, arguments: &[&str]) -> Option<Result<String, String>> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    let said = |it: &[u8]| String::from_utf8_lossy(it).trim().to_owned();
    Some(if output.status.success() { Ok(said(&output.stdout)) } else { Err(said(&output.stderr)) })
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
