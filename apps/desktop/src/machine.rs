//! What this computer brings along: the programs that source control goes through, and the daemon that does the work.

use crucible_kit::{Look, Texts, button, icon_button, working};
use crucible_proto::message::Status;
use crucible_proto::{Failure, Installed, Load, Local, ModelAct, Time};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Select, SelectOption, SelectState, Switch, TextInput};

use crate::app::{App, Connection};
use crate::others;
use crate::overview;
use crate::reason;
use crate::settings::{group, led, line};
use crate::storage::bytes;

/// What the daemon said last about itself and the programs around it.
#[derive(Default)]
pub struct Machine {
    pub known: Option<(Status, Vec<Installed>)>,
    /// The choice of the shell.
    pub shells: SelectState,
    /// The choice of how many subagents may work at once.
    pub at_once: SelectState,
    asking: bool,
    failed: Option<Failure>,
    /// The local models and graphics cards, as the daemon said last.
    pub local: Option<Result<Local, Failure>>,
    /// How busy this computer is, as the daemon said last.
    pub load: Option<Load>,
    /// The groups of Crucible's own tools that are off, once the daemon said it.
    pub groups_off: Option<Vec<String>>,
    /// The model that is being loaded, unloaded or deleted.
    pub acting: Option<String>,
    /// The GGUF file for llama-server, as the user types it.
    pub llama_model: TextEdit,
    /// Which of [`CONTEXTS`] llama-server gets.
    pub llama_context: usize,
    /// Which of [`LAYERS`] go to the graphics card; all, unless the user says otherwise.
    pub llama_layers: usize,
    /// Which of [`IDLE`] llama-server rests at most.
    pub llama_idle: usize,
    /// Whether the models of Ollama stay on the graphics card when llama-server starts there.
    pub llama_keep_ollama: bool,
    /// The name of a model to download, as the user types it.
    pub pull: TextEdit,
    /// The model the user wants to delete, before they say yes.
    pub deleting: Option<String>,
    /// Why the last change to a model failed.
    pub model_failed: Option<Failure>,
}

impl App {
    /// Asks every time, because a program may have been installed since.
    pub fn ask_machine(&mut self) {
        if let Some(link) = &self.link
            && !self.machine.asking
        {
            self.machine.asking = true;
            link.machine();
            link.programs();
            link.local();
            link.load();
            link.tool_groups(None);
        }
        self.ask_loads();
        self.ask_vms();
    }

    pub fn tasks_at_once(&mut self, most: u32) {
        if let Some((status, _)) = &mut self.machine.known {
            status.tasks_at_once = most;
        }
        if let Some(link) = &self.link {
            link.tasks_at_once(most);
        }
    }

    /// Shown at once, and as the daemon says it then.
    pub fn switch_tool_group(&mut self, group: &str, on: bool) {
        if let Some(off) = &mut self.machine.groups_off {
            off.retain(|it| it != group);
            if !on {
                off.push(group.to_owned());
            }
        }
        if let Some(link) = &self.link {
            link.tool_groups(Some((group.to_owned(), on)));
        }
    }

    /// Shown at once. The daemon says how many waited the next time it is asked.
    pub fn act_on_model(&mut self, model: &str, act: ModelAct) {
        let Some(link) = &self.link else { return };
        self.machine.acting = Some(model.to_owned());
        self.machine.model_failed = None;
        link.local_model(model.to_owned(), act);
    }

    /// Starts llama-server with the model in the field, or stops it.
    pub fn llama(&mut self, start: bool) {
        let Some(link) = &self.link else { return };
        let model = self.machine.llama_model.text.trim().to_owned();
        let start = start.then(|| crucible_proto::LlamaStart {
            model,
            context: CONTEXTS[self.machine.llama_context.min(CONTEXTS.len() - 1)],
            gpu_layers: LAYERS[self.machine.llama_layers.min(LAYERS.len() - 1)],
            port: 0,
            free_gpu: !self.machine.llama_keep_ollama,
            idle_minutes: IDLE[self.machine.llama_idle.min(IDLE.len() - 1)],
        });
        self.machine.acting = Some("llama-server".into());
        self.machine.model_failed = None;
        link.llama(start);
    }

    /// Whether Ollama downloads a model now, as the daemon said last.
    pub fn pulling(&self) -> bool {
        matches!(&self.machine.local, Some(Ok(local)) if local.pulling.is_some())
    }

    /// The model named in the field, from Ollama's library.
    pub fn pull_model(&mut self) {
        let name = self.machine.pull.text.trim().to_owned();
        if name.is_empty() || self.machine.acting.is_some() {
            return;
        }
        self.machine.pull = TextEdit::default();
        self.act_on_model(&name, ModelAct::Pull);
    }

    fn delete_model(&mut self) {
        if let Some(model) = self.machine.deleting.take() {
            self.act_on_model(&model, ModelAct::Delete);
        }
    }

    pub fn pause_agents(&mut self, paused: bool) {
        if let Some((status, _)) = &mut self.machine.known {
            status.agents_paused = paused;
            if !paused {
                status.held = 0;
            }
        }
        if let Some(link) = &self.link {
            link.pause_agents(paused);
        }
    }

    pub fn machine_known(&mut self, result: Result<(Status, Vec<Installed>), Failure>) {
        self.machine.asking = false;
        match result {
            Ok(known) => {
                self.machine.known = Some(known);
                self.machine.failed = None;
            }
            Err(failure) => self.machine.failed = Some(failure),
        }
    }
}

/// A program the page knows about, and where its own instructions for installing it are.
struct Known {
    id: &'static str,
    name: &'static str,
    detail: fn(&Texts) -> &'static str,
    guide: &'static str,
}

const PROGRAMS: [Known; 6] = [
    Known {
        id: "git",
        name: "Git",
        detail: |texts| texts.git_detail,
        guide: "https://git-scm.com/downloads",
    },
    Known { id: "gh", name: "GitHub CLI", detail: |texts| texts.gh_detail, guide: "https://cli.github.com/" },
    Known {
        id: "glab",
        name: "GitLab CLI",
        detail: |texts| texts.glab_detail,
        guide: "https://docs.gitlab.com/cli/",
    },
    Known {
        id: "fj",
        name: "Forgejo CLI",
        detail: |texts| texts.fj_detail,
        guide: "https://codeberg.org/forgejo-contrib/forgejo-cli",
    },
    Known {
        id: "gt",
        name: "Gitea CLI",
        detail: |texts| texts.gt_detail,
        guide: "https://gitea.com/gitea/cli",
    },
    Known {
        id: "az",
        name: "Azure CLI",
        detail: |texts| texts.az_detail,
        guide: "https://learn.microsoft.com/cli/azure/install-azure-cli",
    },
];

pub fn source_control(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let machine = &app.machine;
    let programs = PROGRAMS.iter().map(|known| {
        let found = machine.known.as_ref().map(|it| it.1.iter().find(|it| it.id == known.id));
        let version = found.map(|it| it.and_then(|it| it.version.as_deref()));
        let about = line(look, known.name, Some((known.detail)(texts)));
        let about = match version {
            // Not asked yet, or the answer is on its way.
            None => about.children(machine.asking.then(|| working(look, theme.muted))),
            Some(Some(version)) => {
                about.child(text(version.to_owned()).key("version").font(font::SMALL).color(theme.muted))
            }
            Some(None) => {
                let guide = known.guide;
                let missing =
                    text(texts.not_installed).key("missing").font(font::SMALL).color(theme.attention);
                let install = button(look, texts.install, false, true, move |_: &mut App, tx: &mut Tx| {
                    drop(tx.open_url(guide));
                });
                about.child(missing).child(install.key("install").help(guide))
            }
        };
        let sign = if known.id == "git" { &icons::GIT_BRANCH } else { &icons::TERMINAL_2 };
        led(icon(sign, 18.0).key("sign").color(theme.muted).a11y_hidden(), about).key(known.id)
    });
    let failed =
        machine.failed.as_ref().map(|failure| line(look, &reason::said(failure, texts), None).key("failed"));
    let programs = programs.chain(failed).collect();
    vec![
        group(look, "programs", Some(texts.programs), programs),
        group(
            look,
            "hosting",
            Some(texts.issues_and_pulls),
            vec![line(look, texts.hosting_unknown, Some(texts.hosting_detail)).key("state")],
        ),
    ]
}

/// What the system calls itself.
pub fn system() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

fn connection(app: &App, texts: &Texts) -> &'static str {
    match app.connection {
        Connection::Connected => texts.connected,
        Connection::Connecting => texts.connecting,
        Connection::Broken => texts.database_broken,
        Connection::Lost => texts.disconnected,
    }
}

pub fn environments(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let connected = app.connection == Connection::Connected;
    let color = if connected { theme.accent } else { theme.attention };
    let state = text(connection(app, texts)).key("state").font(font::SMALL).color(color);
    let sign = icon(&icons::DEVICE_DESKTOP, 18.0).key("sign").color(theme.muted).a11y_hidden();
    let here = led(sign, line(look, system(), Some(texts.this_machine_detail)).child(state)).key("system");
    let mut rows = vec![here];
    if let Some((status, _)) = &app.machine.known {
        let since = running(status.started, app.now, texts);
        let about = format!("{} {}", texts.version, status.version);
        // They stand below the computer they belong to, in line with its name.
        let below = || el().key("none").size(18.0, 18.0);
        let since = text(since).key("since").font(font::SMALL).color(theme.muted);
        let daemon = led(below(), line(look, texts.daemon, Some(&about)).child(since)).key("daemon");
        let doing = [
            (texts.threads_known)(status.threads as usize),
            (texts.turns_running)(status.active_turns as usize),
            (texts.terminals_open)(status.terminals as usize),
        ];
        let work = led(below(), line(look, texts.right_now, Some(&doing.join(" · ")))).key("work");
        rows.extend(app.machine.load.as_ref().map(|load| led(below(), busy(load, look)).key("load")));
        rows.extend([daemon, work, led(below(), talk(status, look)).key("talk")]);
        if status.tasks_at_once > 0 {
            rows.push(led(below(), at_once(app, status, look, layer)).key("at-once"));
        }
        rows.push(led(below(), shell(app, look, layer)).key("shell"));
    } else if let Some(failure) = &app.machine.failed {
        rows.push(line(look, &reason::said(failure, texts), None).key("failed"));
    }
    if let Some(model) = &app.machine.deleting {
        crate::confirm::Confirm {
            key: "delete-model",
            title: &format!("{}: {model}", texts.model_delete),
            why: texts.model_delete_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.machine.deleting = None),
            act: Some((texts.delete, App::delete_model)),
            harmless: false,
        }
        .show(look, layer);
    }
    let mut all = vec![group(look, "here", Some(texts.this_machine), rows)];
    all.extend(own_tools(app, look));
    all.extend(local(app, look));
    all.push(others::settings(app, look));
    all.extend(crate::vms::groups(app, look, layer));
    all
}

/// Graphics cards and who uses them, and the programs for local models with their models.
fn local(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let known = match &app.machine.local {
        None => return Vec::new(),
        Some(Err(failure)) => {
            return vec![group(
                look,
                "local",
                Some(texts.local_models),
                vec![line(look, &reason::said(failure, texts), None)],
            )];
        }
        Some(Ok(known)) => known,
    };
    let gb = |mib: u64| format!("{:.1}", mib as f64 / 1024.0);
    let mut cards: Vec<El> = known
        .gpus
        .iter()
        .enumerate()
        .map(|(at, it)| {
            let memory = texts.gpu_memory.replacen("{}", &gb(it.used), 1).replacen("{}", &gb(it.total), 1);
            let busy = it.busy.map(|busy| texts.gpu_busy.replacen("{}", &busy.to_string(), 1));
            let sign = icon(&icons::CPU, 18.0).key("sign").color(theme.muted).a11y_hidden();
            led(sign, line(look, &it.name, Some(&memory)).children(busy.map(|it| small(it).key("busy"))))
                .key(format!("gpu-{at}"))
        })
        .collect();
    cards.extend(known.consumers.iter().map(|it| {
        let below = el().key("none").size(18.0, 18.0);
        let detail = texts.gpu_consumer_detail.replacen("{}", &it.pid.to_string(), 1);
        let used = it.used.map(|used| small(format!("{} GB", gb(used))).key("used"));
        led(below, line(look, &it.name, Some(&detail)).children(used)).key(format!("consumer-{}", it.pid))
    }));
    if cards.is_empty() {
        cards.push(line(look, texts.no_graphics_card, None).key("none"));
    }
    let mut models = Vec::new();
    let installed = |name: &str, detail: &str, version: Option<&str>, key: &str| {
        let version = match version {
            Some(version) => small(version.to_owned()).key("version"),
            None => text(texts.not_installed).key("missing").font(font::SMALL).color(theme.attention),
        };
        line(look, name, Some(detail)).child(version).key(key.to_owned())
    };
    match &known.ollama {
        Some(ollama) => {
            let version = ollama.version.as_deref().unwrap_or("");
            models.push(installed("Ollama", texts.ollama_detail, Some(version), "ollama"));
            match &ollama.models {
                Ok(listed) if listed.is_empty() => {
                    models.push(line(look, texts.no_models, None).key("no-models"))
                }
                Ok(listed) => models.extend(listed.iter().enumerate().map(|(at, it)| {
                    let below = el().key("none").size(18.0, 18.0);
                    let loaded = it.loaded.as_ref().map(|it| {
                        text(format!("{} · {it}", texts.model_loaded))
                            .key("loaded")
                            .font(font::SMALL)
                            .color(theme.accent)
                    });
                    let busy = app.machine.acting.as_deref() == Some(it.name.as_str());
                    let free = app.machine.acting.is_none();
                    let (name, act) = (
                        it.name.clone(),
                        if it.loaded.is_some() { ModelAct::Unload } else { ModelAct::Load },
                    );
                    let label = if act == ModelAct::Load { texts.model_load } else { texts.model_unload };
                    let toggle =
                        button(look, label, false, free, move |app: &mut App| app.act_on_model(&name, act))
                            .key("toggle");
                    let name = it.name.clone();
                    let delete = icon_button(look, &icons::TRASH, texts.model_delete)
                        .key("delete")
                        .on_press(move |app: &mut App, _: &mut Tx| app.machine.deleting = Some(name.clone()));
                    let controls = if busy {
                        vec![working(look, theme.muted).key("busy")]
                    } else {
                        vec![toggle, delete]
                    };
                    led(below, line(look, &it.name, Some(&it.size)).children(loaded).children(controls))
                        .key(format!("model-{at}"))
                })),
                Err(said) => models.push(line(look, said, None).key("failed")),
            }
            // A name that is not listed yet is being downloaded.
            let listed =
                ollama.models.as_ref().map(|it| it.iter().map(|it| it.name.as_str()).collect::<Vec<_>>());
            let pulling = app
                .machine
                .acting
                .as_deref()
                .filter(|it| listed.as_ref().is_ok_and(|listed| !listed.contains(it)));
            let field = TextInput::new(&app.machine.pull)
                .label(texts.model_pull)
                .placeholder("qwen2.5-coder:7b")
                .width(Some(200.0))
                .on_edit(|app: &mut App| &mut app.machine.pull)
                .on_submit(|app: &mut App, _| app.pull_model())
                .build(&theme.kit)
                .key("name");
            let ready = !app.machine.pull.text.trim().is_empty()
                && app.machine.acting.is_none()
                && known.pulling.is_none();
            let pull = button(look, texts.model_pull_now, false, ready, App::pull_model).key("pull");
            let controls = match (known.pulling.as_deref(), pulling) {
                (Some(going), _) => {
                    let part =
                        if going.total > 0 { going.completed as f32 / going.total as f32 } else { 0.0 };
                    let said = if going.total > 0 {
                        format!("{} · {} %", going.status, (part * 100.0).round())
                    } else {
                        going.status.clone()
                    };
                    row()
                        .key("controls")
                        .gap(8.0)
                        .center_y()
                        .child(
                            rune::col()
                                .key("progress")
                                .w(220.0)
                                .gap(4.0)
                                .child(small(format!("{} · {said}", going.model)).key("pulling").truncate())
                                .child(crucible_kit::meter(look, part, theme.accent).key("bar")),
                        )
                        .child(working(look, theme.muted).key("busy"))
                }
                (None, Some(name)) => row()
                    .key("controls")
                    .gap(8.0)
                    .center_y()
                    .child(small(name.to_owned()).key("pulling"))
                    .child(working(look, theme.muted).key("busy")),
                (None, None) => row().key("controls").gap(8.0).center_y().child(field).child(pull),
            };
            models.push(
                line(look, texts.model_pull, Some(texts.model_pull_detail)).key("pull").child(controls),
            );
        }
        None => models.push(installed("Ollama", texts.ollama_detail, None, "ollama")),
    }
    if let Some(failure) = &app.machine.model_failed {
        let said = reason::said(failure, texts);
        models.push(
            text(said).key("model-failed").font(font::SMALL).color(theme.attention).wrap().px(14.0).py(10.0),
        );
    }
    models.push(installed(
        "llama-server",
        texts.llama_server_detail,
        known.llama_server.as_deref(),
        "llama-server",
    ));
    if known.llama_server.is_some() {
        models.extend(llama(app, known.llama_running.as_deref(), look));
    }
    vec![
        group(look, "gpus", Some(texts.graphics_cards), cards),
        group(look, "local", Some(texts.local_models), models),
    ]
}

/// How many layers of the model go to the graphics card: all of them first, none last.
const LAYERS: [u32; 5] = [999, 32, 16, 8, 0];

/// After how many minutes without a request llama-server stops; the first is never.
const IDLE: [Option<u32>; 4] = [None, Some(15), Some(30), Some(60)];

/// What llama-server gets to choose from as its context.
const CONTEXTS: [u32; 4] = [4096, 8192, 16384, 32768];

/// The model llama-server runs and what it wrote last, or how to start one.
fn llama(app: &App, running: Option<&crucible_proto::LlamaRunning>, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let busy = app.machine.acting.as_deref() == Some("llama-server");
    let free = app.machine.acting.is_none();
    let mut rows = Vec::new();
    if let Some(running) = running {
        let name = std::path::Path::new(&running.start.model)
            .file_name()
            .map_or_else(|| running.start.model.clone(), |it| it.to_string_lossy().into_owned());
        let detail = match &running.ended {
            Some(how) => format!("{} · {how}", texts.llama_ended),
            None => format!(
                "{} {} · {} {}",
                texts.llama_runs, running.start.port, running.start.context, texts.llama_context
            ),
        };
        let stop = (running.ended.is_none()).then(|| {
            if busy {
                working(look, theme.muted).key("busy")
            } else {
                button(look, texts.llama_stop, false, free, |app: &mut App| app.llama(false)).key("stop")
            }
        });
        rows.push(line(look, &name, Some(&detail)).key("llama-running").children(stop));
        let log: Vec<El> = running
            .log
            .iter()
            .rev()
            .take(8)
            .rev()
            .enumerate()
            .map(|(at, it)| {
                text(it.clone()).key(format!("log-{at}")).font(font::CODE).color(theme.muted).truncate()
            })
            .collect();
        if !log.is_empty() {
            rows.push(col().children(log).key("llama-log").px(14.0).py(8.0));
        }
        if running.ended.is_none() {
            return rows;
        }
    }
    let field = TextInput::new(&app.machine.llama_model)
        .label(texts.llama_start)
        .placeholder("C:\\models\\qwen2.5-coder-7b.gguf")
        .width(Some(260.0))
        .on_edit(|app: &mut App| &mut app.machine.llama_model)
        .on_submit(|app: &mut App, _| app.llama(true))
        .build(&theme.kit)
        .key("model");
    let ready = free && !app.machine.llama_model.text.trim().is_empty();
    let start = if busy {
        working(look, theme.muted).key("busy")
    } else {
        button(look, texts.llama_start_now, false, ready, |app: &mut App| app.llama(true)).key("start")
    };
    let controls = row().key("controls").gap(8.0).center_y().child(field).child(start);
    rows.push(
        line(look, texts.llama_start, Some(texts.llama_start_detail)).key("llama-start").child(controls),
    );
    let names: Vec<String> = CONTEXTS.iter().map(|it| format!("{}k", it / 1024)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-context",
        texts.llama_context,
        Some(texts.llama_context_detail),
        &names,
        (Some(app.machine.llama_context), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_context = at,
    ));
    let names: Vec<String> =
        IDLE.iter().map(|it| it.map_or_else(|| texts.never.to_owned(), |it| format!("{it} min"))).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-idle",
        texts.llama_idle,
        Some(texts.llama_idle_detail),
        &names,
        (Some(app.machine.llama_idle), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_idle = at,
    ));
    let names: Vec<String> = LAYERS
        .iter()
        .map(|it| match it {
            999 => texts.all_layers.to_owned(),
            0 => texts.no_layers.to_owned(),
            it => it.to_string(),
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-gpu",
        texts.llama_gpu,
        Some(texts.llama_gpu_detail),
        &names,
        (Some(app.machine.llama_layers), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_layers = at,
    ));
    let on = LAYERS.get(app.machine.llama_layers).is_some_and(|it| *it > 0);
    // Only of use where it goes to the graphics card.
    if on {
        let free = !app.machine.llama_keep_ollama;
        let switch = Switch::new(free)
            .key("switch")
            .label(texts.llama_free_gpu)
            .hide_label()
            .on_toggle(move |app: &mut App| app.machine.llama_keep_ollama = free)
            .build(&theme.kit)
            .min_h(crucible_theme::size::TARGET)
            .center_y();
        rows.push(
            line(look, texts.llama_free_gpu, Some(texts.llama_free_gpu_detail))
                .key("llama-free")
                .child(switch),
        );
    }
    rows
}

/// A switch for each group of Crucible's own tools.
fn own_tools(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let off = app.machine.groups_off.as_ref()?;
    let groups = [
        ("threads", texts.tools_threads, texts.tools_threads_detail),
        ("agents", texts.tools_agents, texts.tools_agents_detail),
        ("machine", texts.tools_machine, texts.tools_machine_detail),
        ("storage", texts.storage, texts.tools_storage_detail),
        ("models", texts.local_models, texts.tools_models_detail),
        ("model-control", texts.tools_model_control, texts.tools_model_control_detail),
        ("vms", texts.vms, texts.tools_vms_detail),
        ("vm-control", texts.tools_vm_control, texts.tools_vm_control_detail),
        ("forge", texts.tools_forge, texts.tools_forge_detail),
        ("forge-write", texts.tools_forge_write, texts.tools_forge_write_detail),
        ("browser", texts.browser, texts.tools_browser_detail),
        ("browser-logins", texts.tools_browser_logins, texts.tools_browser_logins_detail),
    ];
    let about = text(texts.own_tools_detail)
        .key("about")
        .font(font::SMALL)
        .color(theme.muted)
        .wrap()
        .px(14.0)
        .py(10.0);
    let rows = groups.into_iter().map(|(id, name, detail)| {
        let on = !off.iter().any(|it| it == id);
        let switch = Switch::new(on)
            .key("switch")
            .label(name)
            .hide_label()
            .on_toggle(move |app: &mut App| app.switch_tool_group(id, !on))
            .build(&theme.kit)
            .min_h(crucible_theme::size::TARGET)
            .center_y();
        line(look, name, Some(detail)).child(switch).key(id)
    });
    Some(group(look, "own-tools", Some(texts.own_tools), std::iter::once(about).chain(rows).collect()))
}

/// How many subagents may work at once.
fn at_once(app: &App, status: &Status, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    const CHOICES: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];
    let options = CHOICES.map(|it| SelectOption::new(it.to_string(), it.to_string())).to_vec();
    let choice = Select::options("choice", options)
        .label(texts.tasks_at_once)
        .current(Some(&status.tasks_at_once.to_string()))
        .open_state(&app.machine.at_once, |app: &mut App| &mut app.machine.at_once)
        .on_choose(|app: &mut App, id, _| {
            if let Ok(most) = id.parse() {
                app.tasks_at_once(most);
            }
        })
        .build(&look.theme.kit, layer);
    line(look, texts.tasks_at_once, Some(texts.tasks_at_once_detail)).child(choice)
}

/// The switch that holds every message between agents.
fn talk(status: &Status, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let paused = status.agents_paused;
    let detail = if paused { texts.agents_paused_detail } else { texts.agents_talk_detail };
    let waiting = (status.held > 0).then(|| {
        text((texts.messages_waiting)(status.held as usize))
            .key("waiting")
            .font(font::SMALL)
            .color(theme.attention)
    });
    let switch = Switch::new(!paused)
        .key("switch")
        .label(texts.agents_talk)
        .hide_label()
        .on_toggle(move |app: &mut App| app.pause_agents(!paused))
        .build(&theme.kit)
        .min_h(crucible_theme::size::TARGET)
        .center_y();
    line(look, texts.agents_talk, Some(detail)).children(waiting).child(switch)
}

/// What a new terminal starts here. Only shells: an agent has a terminal of its own.
fn shell(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    /// Instead of the id of a program.
    const SYSTEM: &str = "system";
    let texts = look.texts;
    let shells = app.programs.iter().filter(|it| !it.agent);
    let mut options = vec![SelectOption::new(SYSTEM, texts.shell_of_system)];
    options.extend(shells.map(|it| SelectOption::new(it.id.clone(), it.name.clone())));
    let chosen = app.own_shell().unwrap_or_else(|| SYSTEM.to_owned());
    let choice = Select::options("choice", options)
        .label(texts.shell)
        .current(Some(&chosen))
        .open_state(&app.machine.shells, |app: &mut App| &mut app.machine.shells)
        .on_choose(|app: &mut App, id, _| app.shell = (id != SYSTEM).then(|| id.to_owned()))
        .build(&look.theme.kit, layer);
    line(look, texts.shell, Some(texts.shell_detail)).child(choice)
}

/// Since when the daemon runs, in words.
/// How busy the computer is, in one line: processors, memory, the drive, and since when it runs.
pub fn busy(load: &Load, look: &Look) -> El {
    let texts = look.texts;
    let of = |used: u64, total: u64| {
        texts.used_of.replacen("{}", &bytes(used, texts), 1).replacen("{}", &bytes(total, texts), 1)
    };
    let parts = [
        texts.load_cpu.replacen("{}", &load.cpu.to_string(), 1),
        texts.load_memory.replacen("{}", &of(load.memory_used, load.memory_total), 1),
        texts.load_disk.replacen("{}", &bytes(load.disk_free, texts), 1).replacen(
            "{}",
            &bytes(load.disk_total, texts),
            1,
        ),
        overview::span(0, load.up * 1000)
            .map_or(texts.just_started.to_owned(), |it| texts.running_for.replacen("{}", &it, 1)),
    ];
    let name = if load.system.is_empty() { texts.load } else { load.system.as_str() };
    line(look, name, Some(&parts.join(" · ")))
}

fn running(started: Time, now: Time, texts: &Texts) -> String {
    match overview::span(started, now) {
        Some(span) => texts.running_for.replacen("{}", &span, 1),
        None => texts.just_started.to_owned(),
    }
}
