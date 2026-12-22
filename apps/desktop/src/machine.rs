//! What this computer brings along: the programs that source control goes through, and the daemon that does the work.

use crucible_kit::{Look, Texts, button, working};
use crucible_proto::message::Status;
use crucible_proto::{Failure, Installed, Load, Local, ModelAct, Time};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, icon, text};
use rune_kit::SelectState;

use crate::app::App;
use crate::local;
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
    pub failed: Option<Failure>,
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
    /// Which of [`local::CONTEXTS`] llama-server gets.
    pub llama_context: usize,
    /// Which of [`local::LAYERS`] go to the graphics card; all, unless the user says otherwise.
    pub llama_layers: usize,
    /// Which of [`local::IDLE`] llama-server rests at most.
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

    /// Asks which groups of tools are on.
    pub fn ask_tool_groups(&self) {
        if let Some(link) = &self.link {
            link.tool_groups(None);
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
            context: local::CONTEXTS[self.machine.llama_context.min(local::CONTEXTS.len() - 1)],
            gpu_layers: local::LAYERS[self.machine.llama_layers.min(local::LAYERS.len() - 1)],
            port: 0,
            free_gpu: !self.machine.llama_keep_ollama,
            idle_minutes: local::IDLE[self.machine.llama_idle.min(local::IDLE.len() - 1)],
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

    pub fn delete_model(&mut self) {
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

pub fn source_control(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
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
    let mut page = vec![
        group(look, "programs", Some(texts.programs), programs),
        group(look, "services", Some(texts.services), crate::services::rows(app, look)),
    ];
    page.extend(crate::settings::commits(app, look, layer));
    page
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

/// How much there is to do on this computer now.
pub fn doing(app: &App, texts: &Texts) -> Option<String> {
    let (status, _) = app.machine.known.as_ref()?;
    let doing = [
        (texts.threads_known)(status.threads as usize),
        (texts.turns_running)(status.active_turns as usize),
        (texts.terminals_open)(status.terminals as usize),
    ];
    Some(doing.join(" · "))
}

/// How busy a computer is, in one line: its system, processors, memory, the drive, and since when it runs.
pub fn busy(load: &Load, texts: &Texts) -> String {
    let of = |used: u64, total: u64| {
        texts.used_of.replacen("{}", &bytes(used, texts), 1).replacen("{}", &bytes(total, texts), 1)
    };
    let system = Some(load.system.clone()).filter(|it| !it.is_empty());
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
    system.into_iter().chain(parts).collect::<Vec<_>>().join(" · ")
}

/// Since when the daemon runs, in words.
pub fn running(started: Time, now: Time, texts: &Texts) -> String {
    match overview::span(started, now) {
        Some(span) => texts.running_for.replacen("{}", &span, 1),
        None => texts.just_started.to_owned(),
    }
}
