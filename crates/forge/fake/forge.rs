//! Behaves like `glab api` and `gt api`, with the answers that `answers.json` in its folder holds. What it is asked goes into
//! `asked.jsonl` there.

#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};

use serde_json::{Value, json};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| arguments.iter().position(|it| it == name).map(|at| arguments[at + 1].clone());
    let mut body = String::new();
    std::io::stdin().read_to_string(&mut body).unwrap();
    // `gt` takes the whole address and says how it went next to the answer.
    let gt = arguments.contains(&"--include".to_owned());
    let path = if gt { arguments.last().unwrap().split_once("/api/v1/").unwrap().1 } else { &arguments[1] };
    let asked = format!("{} {path}", after("--method").unwrap());
    let line = json!({
        "asked": asked, "body": serde_json::from_str::<Value>(&body).unwrap_or_default(),
        "host": after("--host").unwrap_or_else(|| std::env::var("GITLAB_HOST").unwrap()),
    });
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open("asked.jsonl").unwrap();
    // Several of these run at once, so a line goes there in one piece.
    log.write_all(format!("{line}\n").as_bytes()).unwrap();

    let answers: Value = serde_json::from_str(&std::fs::read_to_string("answers.json").unwrap()).unwrap();
    // `with` tells apart what is asked at the same address.
    let answer = answers.as_array().unwrap().iter().find(|it| {
        it["asked"] == asked.as_str() && it["with"].as_str().is_none_or(|with| body.contains(with))
    });
    if gt {
        eprintln!(
            "HTTP/1.1 {}\nContent-Type: application/json",
            if answer.is_some() { "200 OK" } else { "404 Not Found" }
        );
    }
    match answer.map(|it| &it["said"]) {
        Some(Value::String(said)) => print!("{said}"),
        Some(said) => print!("{said}"),
        None => {
            println!("{{\"message\":\"404 Not found\"}}");
            eprintln!("glab: 404 Not found (HTTP 404)");
            std::process::exit(1);
        }
    }
}
