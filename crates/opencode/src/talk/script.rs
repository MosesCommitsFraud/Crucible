//! What a script of the tool `execute` does. OpenCode tells all calls of a script at once, and all of them again when one
//! changes. They are shown right after the script, as if the agent had made them itself.

use std::path::Path;

use crucible_acp::tools::{self, text};
use crucible_agent::process::Step;
use crucible_agent::{ProviderEvent, clip, inside};
use crucible_proto::{ItemId, ItemKind, Tool, ToolClass, ToolState};
use serde_json::{Value, json};

use super::{About, Talk, permission, task};
use crate::http::{Ask, escape};
use crate::parts;

/// The tool that runs scripts.
pub(super) const EXECUTE: &str = "execute";
/// So many calls of a script are shown. What changes a file or starts a subagent always is.
const SHOWN: usize = 50;
/// The most that is asked for of what a command said, in bytes.
const SAID: usize = 1024 * 1024;

/// The session and the call of a script.
pub(super) type Key = (String, String);

#[derive(Default)]
pub(super) struct Script {
    /// The subagent it runs in.
    parent: Option<String>,
    /// What its run is called.
    run: String,
    calls: Vec<Call>,
    /// The changes to files. All of one file are told as one.
    files: Vec<Value>,
    /// The call that changed each of them.
    owners: Vec<Option<usize>>,
    commands: Vec<Command>,
    /// Subagents that came before their call, and what they are called.
    early: Vec<(String, String)>,
    /// What the user did not allow.
    pub(super) refused: Vec<String>,
    /// How it ended. Nothing more comes of a call that still runs then.
    end: Option<ToolState>,
}

struct Call {
    id: ItemId,
    told: Value,
    shown: bool,
    refused: bool,
    /// A subagent is known to be of this call.
    taken: bool,
    /// How it was shown last.
    last: Option<Tool>,
}

/// What a command says is not told with its call, so it is asked for.
struct Command {
    shell: String,
    line: String,
    call: Option<usize>,
    exit: Option<i64>,
    said: Option<String>,
}

/// The name that a call would have if the agent had made it itself.
fn name(told: &Value) -> String {
    let name = match (text(&told["tool"]), text(&told["input"]["method"])) {
        ("Bun", "file") => "read",
        ("Bun", "write") => "write",
        ("Bun", "Glob" | "glob") => "glob",
        ("fetch", _) => "webfetch",
        ("agent" | "agent.start", _) => "subagent",
        (name, _) => name,
    };
    // The tools of a server begin with its name.
    name.replace('.', "_")
}

fn class(name: &str) -> ToolClass {
    // It looks for tools.
    if name == "search" { ToolClass::Search } else { parts::class(name) }
}

fn first_line(said: &str) -> &str {
    said.lines().map(str::trim).find(|it| !it.is_empty()).unwrap_or_default()
}

/// How a script begins, which is often a word about what it does.
pub(super) fn title(code: &str) -> String {
    // Texts it works with may stand before it: from `// @input: name <<'END'` to a line `END`.
    let mut code = code.trim_start();
    while let Some((head, rest)) = code.split_once('\n').filter(|it| it.0.starts_with("// @input:")) {
        let end = head.rsplit("<<").next().unwrap_or_default().trim().trim_matches(['\'', '"']);
        let mut length = 0;
        let over = |it: &str| {
            length += it.len();
            it.trim() == end
        };
        if !rest.split_inclusive('\n').any(over) {
            break;
        }
        code = rest[length..].trim_start();
    }
    first_line(code).trim_start_matches(['/', '*', ' ']).to_owned()
}

fn title_of(input: &Value, workdir: &Path) -> String {
    let title = tools::title(input, workdir);
    let others = ["label", "prompt"].map(|it| first_line(text(&input[it])));
    let other = || others.into_iter().find(|it| !it.is_empty()).unwrap_or_default().to_owned();
    if title.is_empty() { other() } else { title }
}

/// Whether a call with this input changed the file.
fn changes(input: &Value, file: &str, workdir: &Path) -> bool {
    let even = |it: &str| inside(it, workdir).replace('\\', "/").trim_start_matches("./").to_owned();
    input["path"].as_str().is_some_and(|it| even(it) == even(file))
        || input["patchText"].as_str().is_some_and(|it| it.contains(&*even(file)) || it.contains(file))
}

impl Script {
    pub(super) fn new(parent: Option<String>) -> Self {
        Self { parent, ..Self::default() }
    }

    /// Takes in how far its calls are, and returns those that changed.
    fn hear(&mut self, metadata: &Value, workdir: &Path) -> Vec<usize> {
        if let Some(files) = metadata["files"].as_array() {
            self.files.clone_from(files);
        }
        let mut changed = Vec::new();
        for (place, told) in metadata["toolCalls"].as_array().into_iter().flatten().enumerate() {
            let name = name(told);
            let class = class(&name);
            if place == self.calls.len() {
                let always = matches!(class, ToolClass::Edit | ToolClass::Task);
                // Its form says the same, and the list of things to do has a place of its own.
                let elsewhere = name == "question" || class == ToolClass::Todo;
                let shown = !elsewhere && (always || self.calls.iter().filter(|it| it.shown).count() < SHOWN);
                let (id, told) = (ItemId::new(), Value::Null);
                self.calls.push(Call { id, told, shown, refused: false, taken: false, last: None });
            }
            if self.calls[place].told == *told {
                continue;
            }
            if told["status"] == "error" && self.calls[place].told["status"] != "error" {
                self.calls[place].refused = self.takes_refusal(&name);
            }
            self.calls[place].told = told.clone();
            changed.push(place);
        }
        self.assign();
        self.owners = self.files.iter().map(|it| self.owner(it, workdir)).collect();
        changed
    }

    /// Whether a call failed because the user did not allow it. Each refusal is of one call.
    fn takes_refusal(&mut self, name: &str) -> bool {
        // It can also have been about where the call went.
        let fits = |it: &String| is_about(it, name) || it == "external_directory";
        self.refused.iter().position(fits).map(|at| self.refused.remove(at)).is_some()
    }

    /// Finds the calls of the commands.
    fn assign(&mut self) {
        for at in 0..self.commands.len() {
            if self.commands[at].call.is_none() {
                let free = |place: usize| self.commands.iter().all(|it| it.call != Some(place));
                let runs = |it: &Call| it.told["input"]["command"] == *self.commands[at].line;
                let mut calls = self.calls.iter().enumerate();
                self.commands[at].call = calls.find(|(place, it)| runs(it) && free(*place)).map(|it| it.0);
            }
        }
    }

    /// The change that a call made. Of several calls that change one file, the first one has it.
    fn diff(&self, place: usize, workdir: &Path) -> Option<String> {
        let diffs: String = self.files_of(Some(place)).filter_map(|it| parts::diff(it, workdir)).collect();
        (!diffs.is_empty()).then_some(diffs)
    }

    /// The files that a call changed, or those that belong to none.
    fn files_of(&self, place: Option<usize>) -> impl Iterator<Item = &Value> {
        self.files.iter().zip(&self.owners).filter(move |it| *it.1 == place).map(|it| it.0)
    }

    fn owner(&self, file: &Value, workdir: &Path) -> Option<usize> {
        self.calls.iter().position(|it| {
            class(&name(&it.told)) == ToolClass::Edit
                && !matches!(text(&it.told["status"]), "error" | "interrupted")
                && changes(&it.told["input"], text(&file["file"]), workdir)
        })
    }

    /// Whether the words of a command that is over are still to come.
    fn awaits(&self, place: usize) -> bool {
        self.calls[place].told["status"] == "completed"
            && self.commands.iter().any(|it| it.call == Some(place) && it.said.is_none())
    }

    fn awaits_any(&self) -> bool {
        (0..self.calls.len()).any(|place| self.calls[place].shown && self.awaits(place))
    }

    fn tool(&self, place: usize, call: &str, workdir: &Path) -> Tool {
        let Call { told, refused, .. } = &self.calls[place];
        let name = name(told);
        let state = match text(&told["status"]) {
            "completed" if self.awaits(place) => ToolState::Running,
            "completed" => ToolState::Done,
            "error" if !refused => ToolState::Failed,
            "error" | "interrupted" => ToolState::Cancelled,
            _ => self.end.unwrap_or(ToolState::Running),
        };
        let command = self.commands.iter().find(|it| it.call == Some(place));
        let output = command.and_then(|it| {
            let said = it.said.as_deref()?.trim_end();
            // As OpenCode says it of a command that the agent runs itself.
            let exit = it.exit.filter(|it| *it != 0).map(|it| format!("Exit code: {it}"));
            Some(
                [said, exit.as_deref().unwrap_or_default()]
                    .join("\n")
                    .trim_end()
                    .trim_start_matches('\n')
                    .into(),
            )
        });
        let mut tool = Tool {
            call: format!("{call}/{place}"),
            class: class(&name),
            name,
            title: title_of(&told["input"], workdir),
            input: told["input"].clone(),
            output: output.unwrap_or_default(),
            diff: None,
            state,
            parent: self.parent.clone(),
            images: Vec::new(),
        };
        if let Some(diff) = self.diff(place, workdir) {
            if tool.title.is_empty() {
                let own = self.files_of(Some(place));
                let names: Vec<_> = own.map(|it| inside(text(&it["file"]), workdir)).collect();
                tool.title = names.join(", ");
            }
            parts::changed(&mut tool, diff);
        }
        tool
    }

    /// Shows what is new about its calls.
    fn show(&mut self, call: &str, workdir: &Path, step: &mut Step<Ask>) {
        for place in 0..self.calls.len() {
            if !self.calls[place].shown {
                continue;
            }
            let tool = self.tool(place, call, workdir);
            let known = &mut self.calls[place];
            if known.last.as_ref() != Some(&tool) {
                known.last = Some(tool.clone());
                step.events.push(ProviderEvent::Item { id: known.id, kind: ItemKind::Tool(tool) });
            }
        }
    }

    /// Changes that belong to no call, so that none is lost.
    fn others(&self, call: &str, workdir: &Path) -> Option<Tool> {
        let others: Vec<_> = self.files_of(None).collect();
        let mut tool = Tool {
            call: format!("{call}/files"),
            name: "edit".into(),
            class: ToolClass::Edit,
            title: String::new(),
            input: Value::Null,
            output: String::new(),
            diff: None,
            state: ToolState::Done,
            parent: self.parent.clone(),
            images: Vec::new(),
        };
        parts::details(&mut tool, &json!({ "files": others }), workdir);
        tool.diff.is_some().then_some(tool)
    }

    /// The call that a subagent belongs to. `last` says that no more calls come.
    fn of_subagent(&mut self, name: &str, last: bool) -> Option<usize> {
        let free = |it: &Call| !it.taken && matches!(text(&it.told["tool"]), "agent" | "agent.start");
        let label = |it: &Call| first_line(text(&it.told["input"]["label"])).to_owned();
        let named = self.calls.iter().position(|it| free(it) && label(it) == first_line(name));
        let any = || self.calls.iter().position(|it| free(it) && (last || label(it).is_empty()));
        let place = named.or_else(any)?;
        self.calls[place].taken = true;
        Some(place)
    }

    /// The call that asks for this, if there is only one that can.
    fn asking(&self, action: &str, resources: &[String], workdir: &Path) -> Option<(String, Value)> {
        let fits = |it: &&Call| {
            let command = text(&it.told["input"]["command"]);
            let title = title_of(&it.told["input"], workdir);
            let has = |it: &String| it == "*" || title == *it || command.contains(it.as_str());
            it.told["status"] == "running" && is_about(action, &name(&it.told)) && resources.iter().all(has)
        };
        let mut found = self.calls.iter().filter(fits);
        let call = found.next().filter(|_| found.next().is_none())?;
        let title = title_of(&call.told["input"], workdir);
        (!title.is_empty()).then(|| (title, call.told["input"].clone()))
    }
}

/// Whether a permission for `action` is one that the tool asks for.
fn is_about(action: &str, name: &str) -> bool {
    let kind = class(action);
    action == name || kind == class(name) && kind != ToolClass::Other
}

impl Talk {
    /// The script tells how far its calls are.
    pub(super) fn script(&mut self, key: &Key, metadata: &Value, step: &mut Step<Ask>) {
        let Some(script) = self.scripts.get_mut(key) else { return };
        let changed = script.hear(metadata, &self.spec.workdir);
        script.show(&key.1, &self.spec.workdir, step);
        let tools: Vec<_> = changed
            .into_iter()
            .map(|it| {
                (script.tool(it, &key.1, &self.spec.workdir), script.calls[it].told["metadata"].clone())
            })
            .collect();
        for (tool, metadata) in tools {
            self.follow(&tool, &metadata, tool.state == ToolState::Done, step);
        }
        self.place_subagents(key, false, step);
        self.name_requests(key, step);
    }

    /// The script is over, or goes on without the turn if it has a `job`.
    pub(super) fn script_ends(
        &mut self,
        key: &Key,
        tool: &mut Tool,
        job: Option<&str>,
        step: &mut Step<Ask>,
    ) {
        self.place_subagents(key, true, step);
        let Some(script) = self.scripts.get_mut(key) else { return };
        script.end = Some(if tool.state == ToolState::Done { ToolState::Done } else { ToolState::Cancelled });
        if job.is_some() {
            script.commands.clear();
        }
        script.show(&key.1, &self.spec.workdir, step);
        let others = script.others(&key.1, &self.spec.workdir);
        step.events
            .extend(others.map(|it| ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Tool(it) }));
        let elsewhere =
            |it: &&Call| !it.shown && !matches!(name(&it.told).as_str(), "question" | "todowrite");
        let hidden = script.calls.iter().filter(elsewhere).count();
        if hidden > 0 {
            let more = format!("[{hidden} more calls of this script are not shown one by one]");
            tool.output = format!("{}\n\n{more}", tool.output).trim_start().into();
        }
        // The subagents that it waits for go on with it.
        let mut helpers = Vec::new();
        for (place, it) in script.calls.iter().enumerate() {
            let call = format!("{}/{place}", key.1);
            let mut of = self.children.iter().filter(|it| *it.1 == call && self.at_work.contains(it.0));
            let title = it.last.as_ref().map(|it| it.title.clone()).unwrap_or_default();
            helpers.extend(of.next().map(|it| (it.0.clone(), call.clone(), title)));
        }
        if !script.awaits_any() {
            self.scripts.remove(key);
        }
        if let Some(job) = job {
            self.goes_on(task(job, &tool.call, &tool.title, ToolClass::Command), step);
            self.jobs.insert(job.into(), tool.clone());
            for (child, call, title) in helpers {
                self.helper_goes_on(&child, &call, &title, step);
            }
        }
    }

    pub(super) fn script_runs(&mut self, key: &Key, run: &str) {
        if let Some(script) = self.scripts.get_mut(key) {
            script.run = run.into();
        }
    }

    pub(super) fn command_begins(&mut self, info: &Value) {
        let of = |it: &str| text(&info["metadata"][it]).to_owned();
        let Some(script) = self.scripts.get_mut(&(of("sessionID"), of("callID"))) else { return };
        let (shell, line) = (text(&info["id"]).into(), text(&info["command"]).into());
        script.commands.push(Command { shell, line, call: None, exit: None, said: None });
        script.assign();
    }

    /// Asks for what a command of a script said.
    pub(super) fn command_ends(&mut self, data: &Value, step: &mut Step<Ask>) {
        let shell = text(&data["id"]);
        let mut commands = self.scripts.values_mut().flat_map(|it| &mut it.commands);
        if let Some(command) = commands.find(|it| it.shell == shell) {
            command.exit = data["exit"].as_i64();
            let path = format!("/api/shell/{}/output?limit={SAID}", escape(shell, ""));
            step.replies.push(self.ask(About::Said(shell.into()), "GET", path, None));
        }
    }

    pub(super) fn command_said(&mut self, shell: &str, said: &str, step: &mut Step<Ask>) {
        let is = |it: &&mut Command| it.shell == shell;
        let mut scripts = self.scripts.iter_mut();
        let found = scripts.find_map(|(key, it)| {
            it.commands.iter_mut().find(is)?.said = Some(clip(said));
            Some((key.clone(), it))
        });
        let Some((key, script)) = found else { return };
        script.show(&key.1, &self.spec.workdir, step);
        if script.end.is_some() && !script.awaits_any() {
            self.scripts.remove(&key);
        }
    }

    /// A session begins. One that a script started with `agent()` is a subagent of that call.
    pub(super) fn session_begins(&mut self, data: &Value, step: &mut Step<Ask>) {
        let (child, run) = (text(&data["sessionID"]), text(&data["metadata"]["codemodeAgent"]["runID"]));
        if run.is_empty() {
            return;
        }
        if let Some((key, script)) = self.scripts.iter_mut().find(|it| it.1.run == run) {
            script.early.push((child.into(), text(&data["title"]).into()));
            let key = key.clone();
            self.place_subagents(&key, false, step);
        } else if let Some(call) = self.jobs.get(run).map(|it| it.call.clone()) {
            self.adopt(child, &call, step);
        }
    }

    fn place_subagents(&mut self, key: &Key, last: bool, step: &mut Step<Ask>) {
        let Some(script) = self.scripts.get_mut(key) else { return };
        for (child, name) in std::mem::take(&mut script.early) {
            let Some(script) = self.scripts.get_mut(key) else { return };
            match script.of_subagent(&name, last) {
                Some(place) => self.adopt(&child, &format!("{}/{place}", key.1), step),
                None if last => self.adopt(&child, &key.1, step),
                None => script.early.push((child, name)),
            }
        }
    }

    /// What a request of a script is about: the call that asks, if it is known by now, else what the request says.
    pub(super) fn asked_by_script(
        &self,
        key: &Key,
        action: &str,
        resources: &[String],
        input: &Value,
    ) -> (String, Value) {
        let script = self.scripts.get(key);
        if let Some(known) = script.and_then(|it| it.asking(action, resources, &self.spec.workdir)) {
            return known;
        }
        let named: Vec<_> = resources.iter().filter(|it| *it != "*").map(String::as_str).collect();
        let given = input.as_object().is_some_and(|it| !it.is_empty());
        let title = match (named.is_empty(), given) {
            (false, _) => named.join(", "),
            (true, true) => input.to_string(),
            (true, false) => action.into(),
        };
        (title, input.clone())
    }

    /// A request often comes before the script tells of the call that asks, which says more.
    fn name_requests(&mut self, key: &Key, step: &mut Step<Ask>) {
        let Some(script) = self.scripts.get(key) else { return };
        for (native, asked) in &mut self.requests {
            if asked.session != key.0 || asked.call.as_ref() != Some(&key.1) {
                continue;
            }
            let found = script.asking(&asked.action, &asked.resources, &self.spec.workdir);
            if let Some((title, input)) = found.filter(|it| it.0 != asked.title) {
                asked.title.clone_from(&title);
                asked.again = true;
                let kind = permission(&asked.action, parts::class(&asked.action), title, input);
                let (id, native) = (asked.id, native.clone());
                step.events.push(ProviderEvent::RequestOpened { id, native, kind });
            }
        }
    }

    pub(super) fn job_changes(&mut self, job: &Value, step: &mut Step<Ask>) {
        if job["kind"] == "codemode" && job["status"] != "running" {
            self.over(text(&job["id"]), step);
        }
    }

    /// A script that went on by itself has a result. It is shown once the agent hears of it.
    pub(super) fn job_ends(&mut self, inbox: &Value, step: &mut Step<Ask>) {
        let payload = &inbox["item"]["payload"];
        let about = &payload["metadata"];
        let job = text(&about["jobID"]);
        if about["source"] != "codemode" {
            return;
        }
        let Some(tool) = self.jobs.remove(job) else { return };
        let said = text(&payload["text"]);
        let within = said.strip_prefix("<background-result").and_then(|it| it.split_once(">\n"));
        let said = within.map_or(said, |it| it.1.trim_end().trim_end_matches("</background-result>"));
        let state = match text(&about["state"]) {
            "completed" => ToolState::Done,
            "cancelled" => ToolState::Cancelled,
            _ => ToolState::Failed,
        };
        let call = format!("{}/result", tool.call);
        let tool = Tool { call, output: clip(said.trim_end()), state, ..tool };
        self.results.insert(text(&inbox["inboxID"]).into(), tool);
        self.over(job, step);
    }
}
