//! What scripts of the tool `execute` do. `scripts.json` is what OpenCode 2.6.7 really said, with other names.

use super::*;

/// What came of a recorded run, in the order in which the thread shows it.
#[derive(Default)]
struct Seen {
    items: Vec<(ItemId, ItemKind)>,
    requests: Vec<(RequestId, String)>,
    background: Vec<Background>,
}

impl Seen {
    fn take(&mut self, events: Vec<ProviderEvent>) {
        for event in events {
            match event {
                ProviderEvent::Item { id, kind } => match self.items.iter_mut().find(|it| it.0 == id) {
                    Some(known) => known.1 = kind,
                    None => self.items.push((id, kind)),
                },
                ProviderEvent::RequestOpened {
                    id,
                    kind: RequestKind::Permission { tool, title, .. },
                    ..
                } => self.requests.push((id, format!("{tool}: {title}"))),
                ProviderEvent::Background(now) => self.background = now,
                _ => {}
            }
        }
    }

    fn tools(&self) -> Vec<&Tool> {
        let tool = |it: &'_ ItemKind| matches!(it, ItemKind::Tool(_));
        let tools = self.items.iter().filter(|it| tool(&it.1));
        tools.map(|it| if let ItemKind::Tool(tool) = &it.1 { tool } else { unreachable!() }).collect()
    }

    /// Each call in a line: what it is below, its name, title and state, and whether it changed a file.
    fn lines(&self) -> Vec<String> {
        let line = |it: &&Tool| {
            let below = it.parent.as_ref().map(|it| format!("{it} > ")).unwrap_or_default();
            let changed = it.diff.as_ref().map(|_| " with a diff").unwrap_or_default();
            format!("{below}{} [{}] {:?}{changed}", it.name, it.title, it.state)
        };
        self.tools().iter().map(line).collect()
    }

    fn output(&self, call: &str) -> &str {
        &self.tools().into_iter().find(|it| it.call == call).unwrap().output
    }

    fn asked(&self) -> Vec<&str> {
        self.requests.iter().map(|it| it.1.as_str()).collect()
    }
}

fn answer_all(talk: &mut Talk, replies: Vec<Ask>, seen: &mut Seen) {
    for ask in replies {
        let shell = ask.path.strip_prefix("/api/shell/").and_then(|it| it.split_once("/output"));
        let answer = match shell {
            Some((shell, _)) => json!({ "data": { "output": format!("{shell} spoke\r\n") } }),
            None => said(&ask.path),
        };
        let step = talk.answered(ask.id, Ok(answer));
        seen.take(step.events);
        answer_all(talk, step.replies, seen);
    }
}

/// Replays a recorded run. The user refuses what was refused there.
fn replay(name: &str) -> (Talk, Seen) {
    let runs: Value = serde_json::from_str(include_str!("../scripts.json")).unwrap();
    let (mut talk, mut seen) = (working(), Seen::default());
    for event in runs[name].as_array().unwrap() {
        let data = &event["data"];
        if event["type"] == "permission.replied" && data["reply"] == "reject" {
            talk.answer(text(&data["requestID"]), &Answer::Deny { reason: String::new() });
        }
        let step = talk.event(event);
        seen.take(step.events);
        answer_all(&mut talk, step.replies, &mut seen);
    }
    (talk, seen)
}

fn progress(talk: &mut Talk, calls: Value) -> Step<Ask> {
    tell(talk, "session.tool.progress", json!({ "id": "c1", "metadata": { "toolCalls": calls } }))
}

fn script(code: &str) -> Talk {
    let mut talk = working();
    begin(&mut talk, "ses_1", "c1", "execute", json!({ "code": code }));
    talk
}

#[test]
fn a_script_shows_its_calls_as_steps() {
    let (_, seen) = replay("steps");
    assert_eq!(
        seen.lines(),
        [
            "execute [const greeting = await tools.read({ path: \"greeting.txt\" });] Done",
            "read [greeting.txt] Done",
            "glob [**/*.txt] Done",
            "edit [greeting.txt] Done with a diff",
            "write [new.txt] Done with a diff",
            "shell [echo done] Done",
            "shell [exit 3] Done",
            // The list of things to do, which has a place of its own.
            "Plan [] Done",
        ]
    );
    let tools = seen.tools();
    assert_eq!(tools[5].output, "sh_1 spoke");
    assert_eq!(tools[6].output.replace('\r', ""), "sh_2 spoke\nExit code: 3");
    assert!(tools[0].output.starts_with("{\"greetingRead\":true"), "the result stays with the script");
    assert!(text(&tools[0].input["code"]).contains("Bun.Glob"), "and so does the script itself");
    assert_eq!(
        tools[3].input,
        json!({ "path": "greeting.txt", "replaceAll": true }),
        "the diff says the rest"
    );
    assert_eq!(seen.asked(), ["edit: greeting.txt", "edit: new.txt", "shell: echo done"]);
}

#[test]
fn servers_of_a_script_are_named_as_always() {
    let (_, seen) = replay("servers");
    assert_eq!(
        seen.lines(),
        [
            "execute [const r1 = await tools.notes.list_notes({});] Done",
            "notes_list_notes [] Done",
            "notes_add_note [] Done",
        ]
    );
    let asked = ["notes_list_notes: notes_list_notes", "notes_add_note: {\"text\":\"milk\"}"];
    assert_eq!(seen.asked(), asked);
}

#[test]
fn subagents_of_a_script_show_what_they_do() {
    let (talk, seen) = replay("subagents");
    let lines = seen.lines();
    assert!(lines[0].starts_with("execute [const a = await agent(") && lines[0].ends_with("] Done"));
    assert_eq!(
        lines[1..],
        [
            "subagent [ask a child] Done",
            "call_1/0 > execute [const r = await tools.shell({ command: \"echo child\" });] Done",
            "call_1/0 > shell [echo child] Done",
            "shell [Start-Sleep -Seconds 12; echo late] Done",
            "write [bun.txt] Done with a diff",
            "subagent [read a file] Done",
            "call_1/3 > execute [const r = await tools.read({ path: \"/work/src/a.txt\" });] Done",
            "call_1/3 > read [src/a.txt] Done",
        ]
    );
    assert!(seen.background.is_empty() && !talk.busy());
    let ids: HashSet<_> = seen.requests.iter().map(|it| it.0).collect();
    assert_eq!(ids.len(), 2, "a request that is told again stays the same");
}

#[test]
fn commands_at_once_keep_their_own_words() {
    let (_, seen) = replay("commands");
    assert_eq!(seen.output("call_1/0"), "sh_2 spoke");
    assert_eq!(seen.output("call_1/1").replace('\r', ""), "sh_1 spoke\nExit code: 3");
}

#[test]
fn a_script_that_fails_says_so() {
    let (_, seen) = replay("failed");
    assert_eq!(
        seen.lines(),
        [
            "execute [const a = await tools.notes.list_notes({});] Failed",
            "notes_list_notes [] Done",
            "shell [exit 3] Done",
            "edit [missing.txt] Failed",
        ]
    );
    assert!(seen.output("call_1").starts_with("Error: File not found: missing.txt"));
}

#[test]
fn what_the_user_refuses_in_a_script_is_no_mistake() {
    let (_, seen) = replay("refused");
    let ends: Vec<_> = seen.tools().iter().map(|it| it.state).collect();
    assert_eq!(ends, [ToolState::Cancelled, ToolState::Done, ToolState::Cancelled]);
}

#[test]
fn a_script_that_is_stopped_keeps_what_it_did() {
    let (_, seen) = replay("stopped");
    let lines = seen.lines();
    assert!(lines[0].ends_with("] Cancelled"));
    let rest = ["write [early.txt] Done with a diff", "shell [Start-Sleep -Seconds 40] Cancelled"];
    assert_eq!(lines[1..], rest);
}

#[test]
fn a_script_that_goes_on_says_later_what_came_of_it() {
    let (talk, seen) = replay("goes on");
    let calls: Vec<_> = seen.tools().iter().map(|it| (it.call.clone(), it.state)).collect();
    let all = ["call_1", "call_1/0", "call_1/1", "call_1/result"];
    assert_eq!(calls, all.map(|it| (it.to_owned(), ToolState::Done)));
    assert_eq!(seen.output("call_1/result"), "late");
    assert!(seen.background.is_empty() && !talk.busy());
}

#[test]
fn a_subagent_goes_on_with_its_script() {
    let mut talk = script("return await agent(\"Look\", { label: \"look\" })");
    let calls = json!([{ "tool": "agent", "status": "running", "input": { "label": "look" } }]);
    tell(&mut talk, "session.tool.durable", json!({ "id": "c1", "data": { "runID": "cm_1" } }));
    progress(&mut talk, calls.clone());
    let made = json!({ "sessionID": "ses_2", "title": "look", "metadata": { "codemodeAgent": { "runID": "cm_1" } } });
    tell(&mut talk, "session.created", made);
    tell(&mut talk, "session.execution.started", json!({ "sessionID": "ses_2" }));
    let mut seen = Seen::default();
    let moved = json!({ "id": "c1", "metadata": { "jobID": "cm_1", "toolCalls": calls } });
    seen.take(tell(&mut talk, "session.tool.success", moved).events);
    let calls: Vec<_> = seen.background.iter().filter_map(|it| it.call.as_deref()).collect();
    assert_eq!(calls, ["c1", "c1/0"]);
    seen.take(tell(&mut talk, "session.execution.succeeded", json!({ "sessionID": "ses_2" })).events);
    assert_eq!(seen.background.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["cm_1"]);
}

#[test]
fn a_script_in_the_background_can_be_stopped() {
    let mut talk = script("// Counts\nreturn 1");
    let mut seen = Seen::default();
    let moved = json!({ "id": "c1", "metadata": { "jobID": "cm_1" } });
    seen.take(tell(&mut talk, "session.tool.success", moved).events);
    let running = &seen.background[0];
    assert_eq!((running.id.as_str(), running.title.as_str()), ("cm_1", "Counts"));
    let ask = talk.stop_background("cm_1").remove(0);
    assert_eq!((ask.method, ask.path.as_str()), ("POST", "/api/experimental/job/cm_1/cancel"));
    let info = json!({ "info": { "kind": "codemode", "id": "cm_1", "status": "cancelled" } });
    let step = tell(&mut talk, "experimental.job.updated", info);
    assert_eq!(step.events, [ProviderEvent::Background(Vec::new())]);
}

#[test]
fn the_same_told_again_shows_nothing_new() {
    let mut talk = script("return 1");
    let calls = |state: &str| json!([{ "tool": "read", "status": state, "input": { "path": "a.txt" } }]);
    assert_eq!(progress(&mut talk, calls("running")).events.len(), 1);
    assert_eq!(progress(&mut talk, calls("running")).events, []);
    let step = progress(&mut talk, calls("completed"));
    assert_eq!((step.events.len(), tool(&step.events[0]).state), (1, ToolState::Done));
}

#[test]
fn a_script_with_many_calls_does_not_flood_the_thread() {
    let mut talk = script("return 1");
    let read = |it: usize| json!({ "tool": "read", "status": "completed", "input": { "path": format!("{it}.txt") } });
    let mut calls: Vec<_> = (0..200).map(read).collect();
    calls.push(json!({ "tool": "edit", "status": "completed", "input": { "path": "a.txt" } }));
    let done = json!({ "id": "c1", "content": [{ "type": "text", "text": "1" }],
        "metadata": { "toolCalls": calls } });
    let mut seen = Seen::default();
    seen.take(tell(&mut talk, "session.tool.success", done).events);
    let count = |class: ToolClass| seen.tools().iter().filter(|it| it.class == class).count();
    assert_eq!(count(ToolClass::Read), 50);
    assert_eq!(count(ToolClass::Edit), 1, "no change is left out");
    assert_eq!(seen.output("c1"), "1\n\n[150 more calls of this script are not shown one by one]");
}

#[test]
fn a_change_that_no_call_tells_of_is_shown() {
    let mut talk = script("return 1");
    let file = |name: &str| json!({ "file": name, "status": "added", "patch": "@@ -0,0 +1 @@\n+x\n" });
    let calls = json!([{ "tool": "write", "status": "completed", "input": { "path": "/work/a.txt" } }]);
    let metadata = json!({ "toolCalls": calls, "files": [file("a.txt"), file("b.txt")] });
    let mut seen = Seen::default();
    seen.take(tell(&mut talk, "session.tool.success", json!({ "id": "c1", "metadata": metadata })).events);
    let mut changed = seen.tools();
    changed.retain(|it| it.diff.is_some());
    assert_eq!(changed.iter().map(|it| &*it.call).collect::<Vec<_>>(), ["c1/0", "c1/files"]);
    assert!(changed[0].diff.as_ref().unwrap().contains("a.txt"));
    assert!(changed[1].diff.as_ref().unwrap().contains("b.txt"));
}

#[test]
fn a_request_gets_the_name_of_its_call_once_that_is_known() {
    let mut talk = script("return 1");
    let asked = json!({ "id": "per_1", "action": "shell", "resources": ["cd a", "ls"],
        "source": { "type": "tool", "id": "c1" } });
    let mut seen = Seen::default();
    seen.take(tell(&mut talk, "permission.asked", asked).events);
    let calls = json!([{ "tool": "shell", "status": "running", "input": { "command": "cd a && ls" } }]);
    seen.take(progress(&mut talk, calls.clone()).events);
    seen.take(progress(&mut talk, calls).events);
    assert_eq!(seen.asked(), ["shell: cd a, ls", "shell: cd a && ls"]);
    let id = seen.requests[0].0;
    assert_eq!(id, seen.requests[1].0);
    talk.answer("per_1", &Answer::Allow);
    let step = tell(&mut talk, "permission.replied", json!({ "requestID": "per_1" }));
    assert_eq!(step.events, [ProviderEvent::RequestClosed { id }], "it may have been on the way");
}

#[test]
fn a_script_is_named_after_what_it_does_and_not_after_its_texts() {
    use crate::talk::script::title;
    assert_eq!(title("\n/* Counts */\nreturn 1"), "Counts */");
    let texts =
        "// @input: a <<'END'\n// Not this\nEND\n// @input: b <<X\nnor this\nX\n\n// Writes both\nreturn 1";
    assert_eq!(title(texts), "Writes both");
    assert_eq!(title("// @input: a <<'END'\nnever over"), "@input: a <<'END'");
    assert_eq!(title(""), "");
}
