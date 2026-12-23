//! The extension on its own, in Node as in Pi.

#![allow(clippy::unwrap_used)]

use std::process::Command;

use serde_json::{Value, json};

#[test]
fn it_asks_and_brings_the_servers_along() {
    let node = |arguments: &[&str]| {
        let mut command = Command::new("node");
        command.args(arguments);
        command
    };
    if !node(&["--version"]).output().is_ok_and(|it| it.status.success()) {
        eprintln!("Node is not installed, so nothing was checked");
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(folder.path().join(name), text).unwrap();
    std::fs::create_dir_all(folder.path().join("node_modules/typebox")).unwrap();
    write("node_modules/typebox/package.json", r#"{ "type": "module", "exports": "./index.js" }"#);
    write("node_modules/typebox/index.js", "export const Type = { Unsafe: (schema) => schema };");
    write("crucible.mjs", include_str!("../src/extension.ts"));
    write("run.mjs", include_str!("extension/run.mjs"));
    write("server.mjs", include_str!("extension/server.mjs"));

    let one = json!({ "name": "one", "command": "node", "args": [folder.path().join("server.mjs")],
        "env": { "TOKEN": "secret" } });
    let gone = json!({ "name": "gone", "command": folder.path().join("nothing") });
    let told = json!({ "asks": true, "servers": [one, gone], "note": "In Crucible." });
    let run = node(&["run.mjs"]).current_dir(&folder).env("CRUCIBLE_PI", told.to_string()).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));

    let said: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(said["systemPrompt"], "Be Pi.\n\nIn Crucible.");
    // Reading goes through, the first question is allowed and the second is not.
    assert_eq!(said["outcome"], json!([false, false, true]));
    assert_eq!(said["asked"][0]["builtin"], true);
    assert_eq!((&said["asked"][1]["tool"], &said["asked"][1]["builtin"]), (&json!("grep"), &json!(false)));
    assert!(said["asked"][2].as_str().unwrap().starts_with("gone: "));
    assert_eq!(said["tools"], json!(["mcp__one__none", "mcp__one__echo"]));
    // What Crucible told it stays with it.
    assert_eq!(said["said"]["content"][0]["text"], "hello secret undefined");
    assert_eq!(said["failed"], true);
}
