//! `crucible mcp`: Crucible's own tools for one agent, over MCP on stdin and stdout, one message a line. The
//! daemon gives every session its token in `CRUCIBLE_TOKEN` and decides what that token may do.

use anyhow::{Context, Result};
use crucible_client::{Client, Profile};
use crucible_proto::{Call, Reply};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// The version of MCP it speaks when the agent names none.
const LATEST: &str = "2025-06-18";

pub async fn serve() -> Result<()> {
    let token = std::env::var("CRUCIBLE_TOKEN")
        .context("CRUCIBLE_TOKEN is not set: only an agent that Crucible started has one")?;
    let note = std::env::var("CRUCIBLE_NOTE").ok();
    let (client, _updates) = Client::start(&Profile::from_environment()?, "crucible-mcp");
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if let Some(answer) = answer(&client, &token, note.as_deref(), &line).await {
            out.write_all(format!("{answer}\n").as_bytes()).await?;
            // Tools that were found are listed from now on, once the agent asks again.
            if found_tools(&line, &answer) {
                let changed = json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" });
                out.write_all(format!("{changed}\n").as_bytes()).await?;
            }
            out.flush().await?;
        }
    }
    Ok(())
}

/// The answer to one line. `note` is for agents that are told in no other way where they run. Notifications and answers to nothing get none.
async fn answer(client: &Client, token: &str, note: Option<&str>, line: &str) -> Option<Value> {
    if line.trim().is_empty() {
        return None;
    }
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(
            json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "not JSON" } }),
        );
    };
    let method = message.get("method")?.as_str()?;
    let id = message.get("id")?.clone();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let mut hello = json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or(LATEST),
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": "crucible", "version": env!("CARGO_PKG_VERSION") },
            });
            if let Some(note) = note {
                hello["instructions"] = note.into();
            }
            Ok(hello)
        }
        "ping" => Ok(json!({})),
        "tools/list" => tools(client, token).await,
        "tools/call" => Ok(used(client, token, &params).await),
        _ => Err((-32601, format!("unknown method: {method}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, said)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": said } })
        }
    })
}

async fn tools(client: &Client, token: &str) -> Result<Value, (i64, String)> {
    match client.call(Call::OwnTools { token: token.to_owned() }).await {
        Ok(Reply::OwnTools { tools }) => {
            let tools: Vec<Value> = tools
                .into_iter()
                .map(|it| json!({ "name": it.name, "description": it.description, "inputSchema": it.schema }))
                .collect();
            Ok(json!({ "tools": tools }))
        }
        Ok(_) => Err((-32603, "the daemon gave an unexpected answer".into())),
        Err(error) => Err((-32603, format!("Crucible: {error}"))),
    }
}

/// Whether the line called `find_tools` and it found any.
fn found_tools(line: &str, answer: &Value) -> bool {
    let called = serde_json::from_str::<Value>(line).ok();
    let name = called.as_ref().and_then(|it| it["params"]["name"].as_str());
    name == Some("find_tools")
        && answer["result"]["isError"] == json!(false)
        && answer["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|it| it.starts_with("These are listed now"))
}

/// What the tool says. A tool that fails says so to the agent, as MCP wants it.
async fn used(client: &Client, token: &str, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default().to_owned();
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let (text, failed) = match client.call(Call::UseTool { token: token.to_owned(), name, arguments }).await {
        Ok(Reply::Used { text, failed }) => (text, failed),
        Ok(_) => ("the daemon gave an unexpected answer".into(), true),
        Err(error) => (format!("Crucible: {error}"), true),
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_hears_when_tools_were_found() {
        let call = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"find_tools"}}"#;
        let said = |text: &str| json!({ "result": { "isError": false, "content": [{ "type": "text", "text": text }] } });
        assert!(found_tools(call, &said("These are listed now:\n- list_vms: …")));
        assert!(!found_tools(call, &said("No tool fits.")));
        assert!(!found_tools(&call.replace("find_tools", "list_threads"), &said("These are listed now")));
    }

    #[tokio::test]
    async fn it_speaks_mcp_without_asking_the_daemon_where_it_need_not() {
        let dir = tempfile::tempdir().unwrap();
        let (client, _updates) = Client::start(&Profile::new(dir.path()), "test");
        let ask = |line: &'static str| answer(&client, "t", None, line);
        let start = ask(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        );
        let start = start.await.unwrap();
        assert_eq!(start["id"], 1);
        assert_eq!(start["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(start["result"]["serverInfo"]["name"], "crucible");
        assert!(start["result"]["capabilities"]["tools"].is_object());
        assert!(start["result"].get("instructions").is_none());
        let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
        let told = answer(&client, "t", Some("In Crucible."), hello).await.unwrap();
        assert_eq!(told["result"]["instructions"], "In Crucible.");
        assert_eq!(ask(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).await, None);
        assert_eq!(ask(r#"{"jsonrpc":"2.0","id":2,"result":{}}"#).await, None);
        assert_eq!(ask("").await, None);
        let unknown = ask(r#"{"jsonrpc":"2.0","id":"x","method":"resources/list"}"#).await.unwrap();
        assert_eq!((unknown["id"].as_str(), unknown["error"]["code"].as_i64()), (Some("x"), Some(-32601)));
        assert_eq!(ask("{").await.unwrap()["error"]["code"], -32700);
        assert_eq!(ask(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#).await.unwrap()["result"], json!({}));
    }
}
